//! `sclbench card tags`: read PLC tag tables (class `00000003`) from an
//! S7-1500 / PLCSIM Advanced OMSSTORE folder or `.img` file and print them
//! or write a CSV that `sclbench io import` can read.

use crate::exit::Failure;
use crate::io::card::{CardSource, load_dictionaries};
use sclbench_s7card::{
    OmsFile, TAG_CLASS_FOLDER, TAG_COMMENTS_ATTR, TAG_TABLE_ATTR, TagRow, TagTable,
    parse_tag_object, sort_tag_rows,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

const IMPORTABLE_TYPES: &[&str] = &[
    "BOOL",
    "BYTE",
    "CHAR",
    "WORD",
    "INT",
    "S5TIME",
    "DATE",
    "DWORD",
    "DINT",
    "REAL",
    "TIME",
    "TIME_OF_DAY",
    "TOD",
    "TIMER",
    "COUNTER",
];

fn csv_cell(s: &str) -> String {
    if s.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

fn format_csv(rows: &[TagRow]) -> (String, BTreeMap<String, usize>) {
    let mut lines = vec!["Address;Tag;Type;Description;Device;Sheet".to_owned()];
    let mut omitted: BTreeMap<String, usize> = BTreeMap::new();
    for row in rows {
        let ty = row.effective_type().to_ascii_uppercase();
        if row.malformed || !IMPORTABLE_TYPES.contains(&ty.as_str()) {
            *omitted.entry(ty).or_default() += 1;
            continue;
        }
        let desc = row.comments.first().map(|(_, t)| t.as_str()).unwrap_or("");
        lines.push(format!(
            "{};{};{};{};;",
            csv_cell(&row.address),
            csv_cell(&row.name),
            csv_cell(&ty),
            csv_cell(desc),
        ));
    }
    (format!("{}\n", lines.join("\n")), omitted)
}

fn format_omitted(omitted: &BTreeMap<String, usize>) -> String {
    let total: usize = omitted.values().sum();
    let parts: Vec<String> = omitted.iter().map(|(k, v)| format!("{v} {k}")).collect();
    format!("{total} rows not in the CSV: {}", parts.join(", "))
}

/// Addresses more than one tag has, with their names: TIA allows it, `io import` takes one row per address.
fn shared_addresses(rows: &[TagRow]) -> Vec<String> {
    let mut names: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for row in rows.iter().filter(|row| !row.malformed) {
        names.entry(&row.address).or_default().push(&row.name);
    }
    names
        .into_iter()
        .filter(|(_, names)| names.len() > 1)
        .map(|(address, names)| format!("{address} ({})", names.join(", ")))
        .collect()
}

/// Read the card's class `00000003` tag tables with the same parser as `card tags`.
pub(crate) fn read_tag_table(
    source: &mut CardSource,
    dictionaries: &sclbench_s7card::Dictionaries,
) -> Result<(TagTable, usize), Failure> {
    let body_files = source.read_class_files(TAG_CLASS_FOLDER, "1")?;
    let mut table = TagTable::default();
    let mut seen_names = BTreeSet::new();
    let mut failed = 0usize;

    for bytes in body_files {
        let file = match OmsFile::parse(&bytes) {
            Ok(f) => f,
            Err(error) => {
                failed += 1;
                eprintln!("class {TAG_CLASS_FOLDER}: {error}");
                continue;
            }
        };
        for object in &file.objects {
            let mut table_docs = Vec::new();
            let mut comment_docs = Vec::new();
            for doc in object.documents() {
                if doc.attribute_id != TAG_TABLE_ATTR && doc.attribute_id != TAG_COMMENTS_ATTR {
                    continue;
                }
                match sclbench_s7card::decompress(doc.payload, dictionaries) {
                    Ok(xml) => {
                        if doc.attribute_id == TAG_TABLE_ATTR {
                            table_docs.push(xml);
                        } else {
                            comment_docs.push(xml);
                        }
                    }
                    Err(error) => {
                        failed += 1;
                        eprintln!(
                            "class {TAG_CLASS_FOLDER} object {:02X}{:02X}{:02X}{:02X} {}: {error}",
                            object.id[0],
                            object.id[1],
                            object.id[2],
                            object.id[3],
                            doc.label()
                        );
                    }
                }
            }
            let t_refs: Vec<&[u8]> = table_docs.iter().map(Vec::as_slice).collect();
            let c_refs: Vec<&[u8]> = comment_docs.iter().map(Vec::as_slice).collect();
            if (!t_refs.is_empty() || !c_refs.is_empty())
                && let Err(error) = parse_tag_object(&t_refs, &c_refs, &mut table, &mut seen_names)
            {
                failed += 1;
                eprintln!("class {TAG_CLASS_FOLDER}: {error}");
            }
        }
    }
    sort_tag_rows(&mut table);
    Ok((table, failed))
}

/// `sclbench card tags FOLDER|IMAGE [OUT.csv] [--json] [--dicts DIR]`
pub fn tags(
    folder: &Path,
    out_csv: Option<&Path>,
    json: bool,
    explicit_dicts: Option<&Path>,
) -> Result<(), Failure> {
    let mut source = CardSource::open(folder)?;
    let loaded = load_dictionaries(explicit_dicts)?;
    if loaded.dictionaries.is_empty() {
        return Err(Failure::input(format!(
            "no dictionaries in {}: put the XML dictionary files there (default is the card-dicts folder in the cache folder, beside sysif.txt)",
            loaded.dir.display()
        )));
    }

    let (table, failed) = read_tag_table(&mut source, &loaded.dictionaries)?;

    let mut omitted: BTreeMap<String, usize> = BTreeMap::new();
    if let Some(csv_path) = out_csv {
        let (body, om) = format_csv(&table.rows);
        omitted = om;
        fs::write(csv_path, body.as_bytes())
            .map_err(|error| Failure::input(format!("{}: {error}", csv_path.display())))?;
    }

    if json {
        let rows: Vec<_> = table
            .rows
            .iter()
            .map(|r| {
                serde_json::json!({
                    "name": r.name,
                    "address": r.address,
                    "type": r.effective_type(),
                    "width": r.width,
                    "malformed": r.malformed,
                    "comments": r.comments.iter().map(|(lang, text)| {
                        serde_json::json!({ "lang": lang, "text": text })
                    }).collect::<Vec<_>>(),
                })
            })
            .collect();
        let value = serde_json::json!({
            "tags": rows,
            "totals": {
                "tags": table.rows.len(),
                "missing_type": table.issues.missing_types,
                "malformed": table.issues.malformed_rows,
                "multi_language": table.issues.multi_language_tags,
                "comments_without_ref_id": table.issues.comments_without_ref_id,
                "orphan_comments": table.issues.orphan_comments,
                "duplicate_lids": table.issues.duplicate_lids,
                "duplicate_names": table.issues.duplicate_names,
                "not_in_csv": omitted,
                "failed": failed,
            },
        });
        outln!(
            "{}",
            serde_json::to_string_pretty(&value)
                .map_err(|error| Failure::input(error.to_string()))?
        )?;
    } else if let Some(csv_path) = out_csv {
        let written = table.rows.len() - omitted.values().sum::<usize>();
        outln!(
            "wrote {} of {} tags to {}, {} without type, {} malformed, {} multi-language, {} comments without RefID, {} orphan comments, {} duplicate LIDs, {} duplicate names, {} failed",
            written,
            table.rows.len(),
            csv_path.display(),
            table.issues.missing_types,
            table.issues.malformed_rows,
            table.issues.multi_language_tags,
            table.issues.comments_without_ref_id,
            table.issues.orphan_comments.len(),
            table.issues.duplicate_lids.len(),
            table.issues.duplicate_names.len(),
            failed
        )?;
        if !omitted.is_empty() {
            outln!("{}", format_omitted(&omitted))?;
        }
    } else {
        outln!("Address\tType\tWidth\tName\tLang\tComment")?;
        for row in &table.rows {
            let (lang, text) = row
                .comments
                .first()
                .map(|(l, t)| (l.as_str(), t.as_str()))
                .unwrap_or(("", ""));
            outln!(
                "{}\t{}\t{}\t{}\t{}\t{}",
                row.address,
                row.effective_type(),
                row.width,
                row.name,
                lang,
                text
            )?;
        }
        outln!(
            "{} tags, {} without type, {} malformed, {} multi-language, {} comments without RefID, {} orphan comments, {} duplicate LIDs, {} duplicate names, {} failed",
            table.rows.len(),
            table.issues.missing_types,
            table.issues.malformed_rows,
            table.issues.multi_language_tags,
            table.issues.comments_without_ref_id,
            table.issues.orphan_comments.len(),
            table.issues.duplicate_lids.len(),
            table.issues.duplicate_names.len(),
            failed
        )?;
    }

    let shared = shared_addresses(&table.rows);
    if !shared.is_empty() {
        eprintln!(
            "one address, several tags (io import takes one row per address, keep one in the CSV): {}",
            shared.join("; ")
        );
    }
    if !table.issues.orphan_comments.is_empty() {
        eprintln!(
            "orphan tag comments (no matching LID): {}",
            table.issues.orphan_comments.join(", ")
        );
    }
    if !table.issues.duplicate_lids.is_empty() {
        eprintln!(
            "duplicate tag LIDs: {}",
            table.issues.duplicate_lids.join(", ")
        );
    }
    if !table.issues.duplicate_names.is_empty() {
        eprintln!(
            "duplicate tag names: {}",
            table.issues.duplicate_names.join(", ")
        );
    }
    if failed > 0 || table.issues.malformed_rows > 0 {
        return Err(Failure::input(format!(
            "{failed} failed, {} malformed",
            table.issues.malformed_rows
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn end_to_end_tags_csv_imports_cleanly() {
        let tags_xml = br#"<IdentContainer>
          <Ident LID="1" Name="RunBit" Scope="Global"><SimpleType>Bool</SimpleType><Access>
            <SimpleAccess Range="Input" ByteNumber="0" BitNumber="2" Width="Bit" />
          </Access></Ident>
          <Ident LID="2" Name="SpeedWord" Scope="Global"><SimpleType>Int</SimpleType><Access>
            <SimpleAccess Range="Output" ByteNumber="4" Width="Word" />
          </Access></Ident>
          <Ident LID="3" Name="TempReal" Scope="Global"><SimpleType>Real</SimpleType><Access>
            <SimpleAccess Range="Memory" ByteNumber="10" Width="DWord" />
          </Access></Ident>
          <Ident LID="4" Name="WaitTmr" Scope="Global"><SimpleType>Timer</SimpleType><Access>
            <SimpleAccess Range="Timer" ByteNumber="5" />
          </Access></Ident>
          <Ident LID="5" Name="LongVal" Scope="Global"><SimpleType>LReal</SimpleType><Access>
            <SimpleAccess Range="Memory" ByteNumber="24" BitNumber="0" Width="Bit" />
          </Access></Ident>
          <Ident LID="6" Name="UntypedWord" Scope="Global"><SimpleType /><Access>
            <SimpleAccess Range="Input" ByteNumber="8" Width="Word" />
          </Access></Ident>
        </IdentContainer>"#;
        let mut table = TagTable::default();
        let mut seen = BTreeSet::new();
        parse_tag_object(&[tags_xml], &[], &mut table, &mut seen).unwrap();
        sort_tag_rows(&mut table);
        assert_eq!(table.issues.missing_types, 1);

        let (csv, omitted) = format_csv(&table.rows);
        assert_eq!(omitted.get("LREAL"), Some(&1));
        assert_eq!(omitted.len(), 1);

        assert!(shared_addresses(&table.rows).is_empty());
        let mut twice = table.rows.clone();
        twice[1].address = twice[0].address.clone();
        assert_eq!(shared_addresses(&twice), ["%I0.2 (RunBit, UntypedWord)"]);

        let parsed = crate::io::table::parse("tags.csv", csv.as_bytes()).unwrap();
        assert_eq!(parsed.rows.len(), 5);
        assert_eq!(parsed.rows[0].key, "I 0.2");
        assert_eq!(parsed.rows[1].key, "IW 8");
        assert_eq!(parsed.rows[2].key, "QW 4");
        assert_eq!(parsed.rows[3].key, "MD 10");
        assert_eq!(parsed.rows[4].key, "T 5");
    }
}
