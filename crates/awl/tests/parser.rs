use sclbench_awl::{parse_sdf, split_source};

#[test]
fn split_round_trip_and_ignore_tokens_in_strings_comments() {
    let data = include_bytes!("fixtures/basic.scl");
    let split = split_source(data);
    assert_eq!(split.units.len(), 1);
    assert_eq!(split.units[0].identifier, b"\"Unit A\"");
    assert!(
        split.units[0]
            .attributes
            .contains(&sclbench_awl::Attribute {
                key: b"TITLE".to_vec(),
                value: b"Example".to_vec(),
            })
    );
    assert!(
        split.units[0]
            .attributes
            .contains(&sclbench_awl::Attribute {
                key: b"S7_language".to_vec(),
                value: b"SCL".to_vec(),
            })
    );
    let mut rebuilt = Vec::new();
    for (i, unit) in split.units.iter().enumerate() {
        let (a, b) = split.gaps[i];
        rebuilt.extend_from_slice(&data[a..b]);
        rebuilt.extend_from_slice(&data[unit.byte_start..unit.byte_end]);
    }
    let (a, b) = *split.gaps.last().unwrap();
    rebuilt.extend_from_slice(&data[a..b]);
    assert_eq!(rebuilt, data);
}

#[test]
fn sdf_preserves_padding() {
    let rows = include_bytes!("fixtures/symbols.sdf");
    let got = parse_sdf(rows);
    assert_eq!(got.entries.len(), 1);
    assert_eq!(got.entries[0].name, b"Symbol  ");
    assert_eq!(got.entries[0].data_type, b"BOOL   ");
    assert_eq!(got.entries[0].comment, b"Comment  ");
}

#[test]
fn recognizes_absolute_units_and_preserves_non_utf8_body_bytes() {
    let data = b"TYPE UDT 7\nSTRUCT\nEND_STRUCT\nEND_TYPE\nDATA_BLOCK DB 12\nBEGIN\n  BYTE := 0;\nEND_DATA_BLOCK\nFUNCTION_BLOCK FB 4\nBEGIN\nEND_FUNCTION_BLOCK\nFUNCTION FC 21 : INT\nBEGIN\n  // non-UTF8: \xff\nEND_FUNCTION\nORGANIZATION_BLOCK OB 1\nBEGIN\nEND_ORGANIZATION_BLOCK\n";
    let result = split_source(data);
    assert_eq!(result.units.len(), 5);
    assert_eq!(
        result
            .units
            .iter()
            .map(|u| u.identifier.as_slice())
            .collect::<Vec<_>>(),
        [b"UDT 7".as_slice(), b"DB 12", b"FB 4", b"FC 21", b"OB 1"]
    );
    assert_eq!(result.units[3].line_end, 15);
}

#[test]
fn lexer_protects_single_quotes_pragmas_and_whole_line_terminators() {
    let data=b"FUNCTION FC 1\n s := '(*';\n s := 'a''(*';\n {\nEND_FUNCTION\n}\nEND_FUNCTION // done\nFUNCTION FC 2\nBEGIN\nEND_FUNCTION\n";
    let p = split_source(data);
    assert_eq!(p.units.len(), 2);
    assert_eq!(p.units[0].identifier, b"FC 1");
}
#[test]
fn headers_are_case_insensitive_and_stop_identifier_at_comments() {
    let p = split_source(b"data_block\tDB 1 // note\nBEGIN\nEND_DATA_BLOCK\n");
    assert_eq!(p.units[0].identifier, b"DB 1");
}
#[test]
fn sdf_keeps_quotes_as_is_reports_malformed_and_keeps_raw_bytes() {
    // VM evidence in dsym: STEP 7 keeps `""` as two quotes without unescaping.
    let p = parse_sdf(b"\"a\"\"b\",\"I 0.0\",\"BOOL\",\"x\xff\"\n\"bad\n");
    assert_eq!(p.entries[0].name, b"a\"\"b");
    assert_eq!(p.entries[0].comment, b"x\xff");
    assert_eq!(p.diagnostics.len(), 1);
}
#[test]
fn truncated_block_has_diagnostic_and_raw_round_trip_is_exact() {
    let d = b"FUNCTION FC 1\nBEGIN\n";
    let p = split_source(d);
    assert_eq!(p.diagnostics.len(), 1);
    assert_eq!(&d[p.units[0].byte_start..p.units[0].byte_end], d);
}

#[test]
fn attributes_stop_at_body_and_preserve_raw_values_and_pragma_pairs() {
    let input = b"DATA_BLOCK DB 5\nTITLE : \xff\n{ S7_language := '7(1) Russian'; owner := 'synthetic' }\nBEGIN\n x := y;\nEND_DATA_BLOCK\n";
    let parsed = split_source(input);
    let attrs = &parsed.units[0].attributes;
    assert!(
        attrs
            .iter()
            .any(|a| a.key == b"TITLE" && a.value == b"\xff")
    );
    assert!(
        attrs
            .iter()
            .any(|a| a.key == b"S7_language" && a.value == b"7(1) Russian")
    );
    assert!(
        attrs
            .iter()
            .any(|a| a.key == b"owner" && a.value == b"synthetic")
    );
    assert!(!attrs.iter().any(|a| a.key == b"x"));
}

#[test]
fn quoted_header_values_read_as_the_record_has_them() {
    let parsed = split_source(
        b"DATA_BLOCK DB 5\nAUTHOR : 'A$'B'\nFAMILY : 'E-DEMO'\nNAME : 'A$$B'\nVERSION : '0.1'\nBEGIN\nEND_DATA_BLOCK\n",
    );
    let attrs = &parsed.units[0].attributes;
    let value = |key: &str| {
        attrs
            .iter()
            .find(|a| a.key == key.as_bytes())
            .map(|a| String::from_utf8_lossy(&a.value).into_owned())
    };
    assert_eq!(value("AUTHOR").as_deref(), Some("A'B"));
    assert_eq!(value("FAMILY").as_deref(), Some("E-DEMO"));
    assert_eq!(value("NAME").as_deref(), Some("A$B"));
    assert_eq!(value("VERSION").as_deref(), Some("0.1"));
}

#[test]
fn db_type_reference_ends_header() {
    let parsed =
        split_source(b"DATA_BLOCK DB 5\nTITLE : Example\n\"UDT 3\"\nvalue := 1;\nEND_DATA_BLOCK\n");
    assert_eq!(parsed.units[0].attributes.len(), 1);
    assert_eq!(parsed.units[0].attributes[0].key, b"TITLE");
}

#[test]
fn declaration_tree_covers_sections_nested_types_and_db_actuals() {
    use sclbench_awl::{layout, parse_declarations};
    use std::collections::HashMap;
    let src = br#"TYPE UDT 7
STRUCT
 a : INT;
 nested : STRUCT
  b : STRING[12];
 END_STRUCT;
 vals : ARRAY [1..2, 0..3] OF STRUCT
  c : BOOL;
 END_STRUCT;
END_STRUCT
END_TYPE
FUNCTION FC 2 : REAL
VAR_INPUT
 x { S7_m_c := 'true' } : ARRAY [1..2] OF UDT 7;
END_VAR
VAR_TEMP
 tmp : BYTE;
END_VAR
BEGIN
END_FUNCTION
DATA_BLOCK DB 3
"UDT 7"
STRUCT
 a : INT;
END_STRUCT
BEGIN
 a := 4;
 nested.b := 'x';
END_DATA_BLOCK
"#;
    let p = sclbench_awl::split_source(src);
    assert_eq!(p.units.len(), 3);
    let trees = p
        .units
        .iter()
        .map(|u| parse_declarations(u, src))
        .collect::<Vec<_>>();
    assert!(trees.iter().all(|t| t.diagnostics.is_empty()));
    assert_eq!(trees[0].tree.sections[0].declarations.len(), 3);
    assert_eq!(trees[1].tree.sections.len(), 2);
    assert_eq!(trees[1].tree.return_type.as_deref(), Some(&b"REAL"[..]));
    assert_eq!(
        trees[1].tree.sections[0].declarations[0].attributes.len(),
        1
    );
    assert_eq!(trees[2].tree.actuals.len(), 2);
    let map = HashMap::from([(b"UDT 7".to_vec(), trees[0].tree.clone())]);
    assert!(
        layout(&p.units[1], &map).tree.sections[0].declarations[0]
            .ty
            .starts_with(b"ARRAY")
    );
}

#[test]
fn declarations_preserve_symbolic_reference_and_instance_reference() {
    use sclbench_awl::parse_declarations;
    for (kind, id, body) in [
        (
            "DATA_BLOCK",
            "DB 1",
            b"\"StateType\"\nBEGIN\nEND_DATA_BLOCK\n".as_slice(),
        ),
        (
            "FUNCTION_BLOCK",
            "FB 2",
            b"VAR\n child : FB 3;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n",
        ),
        ("DATA_BLOCK", "DB 4", b"SFB 5\nBEGIN\nEND_DATA_BLOCK\n"),
    ] {
        let mut src = format!(
            "{} {}\n",
            if kind == "DATA_BLOCK" {
                "DATA_BLOCK"
            } else {
                "FUNCTION_BLOCK"
            },
            id
        )
        .into_bytes();
        src.extend_from_slice(body);
        let p = sclbench_awl::split_source(&src);
        assert_eq!(p.units.len(), 1);
        let t = parse_declarations(&p.units[0], &src);
        assert!(t.diagnostics.is_empty());
    }
}

#[test]
fn layouts_expand_udts_without_flattening_and_keep_real_differences() {
    use sclbench_awl::{layout, parse_declarations};
    use std::collections::HashMap;

    let upload = b"TYPE UDT 9\nSTRUCT\n value : INT;\nEND_STRUCT\nEND_TYPE\nDATA_BLOCK DB 9\nSTRUCT\n x : UDT 9;\nSTRUCT\n value : INT;\nEND_STRUCT ;\n y : ARRAY [1..2] OF UDT 9;\nSTRUCT\n value : INT;\nEND_STRUCT ;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
    let offline = b"TYPE UDT 9\nSTRUCT\n value : INT;\nEND_STRUCT\nEND_TYPE\nDATA_BLOCK DB 9\nSTRUCT\n x : STRUCT\n value : INT;\nEND_STRUCT;\n y : ARRAY [1..2] OF STRUCT\n value : INT;\nEND_STRUCT;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
    let parse = |src: &[u8], resolve_types: bool| {
        let split = sclbench_awl::split_source(src);
        let udts = split
            .units
            .iter()
            .filter(|u| u.kind == sclbench_awl::UnitKind::Type)
            .map(|u| (u.identifier.clone(), parse_declarations(u, src).tree))
            .collect::<HashMap<_, _>>();
        let db = split
            .units
            .iter()
            .find(|u| u.kind == sclbench_awl::UnitKind::DataBlock)
            .unwrap();
        if resolve_types {
            layout(db, &udts).tree
        } else {
            layout(db, &HashMap::new()).tree
        }
    };
    assert_eq!(parse(upload, false), parse(offline, true));

    let different = b"FUNCTION_BLOCK FB 1\nVAR\n x : DINT;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    let other = b"FUNCTION_BLOCK FB 1\nVAR\n x : INT;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    let get_layout = |src: &[u8]| {
        let split = sclbench_awl::split_source(src);
        layout(&split.units[0], &HashMap::new()).tree
    };
    assert_ne!(get_layout(different), get_layout(other));
}
