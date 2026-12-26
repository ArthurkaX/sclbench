//! The oracle catalog: one row per network of our own synthetic probe
//! sources, `hex` the bytes STEP 7 compiled and `stl` the text STEP 7 printed
//! for them (its symbolic rows are replaced by the absolute source text, since
//! a standalone decode has no symbol table). Every row is decoded on its own,
//! with an interface that only declares locals (the probes declare theirs),
//! and compared after the verifier's normalisation.
//!
//! `catalog_failing.tsv` lists the rows that do not match yet. It may only
//! shrink: a row outside it that fails, or a row in it that passes, fails the
//! test, so the list always says exactly where the decoder stands.

use sclbench_awl::canonical_line;
use sclbench_mc7::{Blocks, Interface, NetworkTable, decode_code, decode_with_network_table};
use std::collections::{BTreeMap, BTreeSet};

const CATALOG: &str = include_str!("catalog.tsv");
const FAILING: &str = include_str!("catalog_failing.tsv");

struct Row<'a> {
    stl: &'a str,
    hex: &'a str,
    run: &'a str,
}

fn rows() -> Vec<Row<'static>> {
    CATALOG
        .lines()
        .skip(1)
        .map(|line| {
            let fields = line.split('\t').collect::<Vec<_>>();
            Row {
                stl: fields[0],
                hex: fields[1],
                run: fields[2],
            }
        })
        .collect()
}

fn bytes(hex: &str) -> Vec<u8> {
    hex.split_whitespace()
        .map(|byte| u8::from_str_radix(byte, 16).expect("catalog hex is two hex digits per byte"))
        .collect()
}

const JUMPS: [&str; 18] = [
    "JU", "JC", "JCN", "JCB", "JNB", "JBI", "JNBI", "JO", "JOS", "JZ", "JN", "JP", "JM", "JPZ",
    "JMZ", "JUO", "JL", "LOOP",
];

/// Label names come from ADDINFO, which a standalone network does not have:
/// labels are renamed in order of first appearance on both sides, so only the
/// jump structure is compared.
fn rename_labels(lines: Vec<String>) -> Vec<String> {
    let mut names = BTreeMap::<String, String>::new();
    let mut rename = |label: &str| {
        let next = format!("L{}", names.len());
        names.entry(label.to_string()).or_insert(next).clone()
    };
    lines
        .into_iter()
        .map(|line| {
            let mut rest = line.as_str();
            let mut out = String::new();
            while let Some((label, tail)) = rest.split_once(": ") {
                if label.contains(' ') {
                    break;
                }
                out.push_str(&rename(label));
                out.push_str(": ");
                rest = tail;
            }
            match rest.split_once(' ') {
                Some((mnemonic, target)) if JUMPS.contains(&mnemonic) => {
                    out.push_str(&format!("{mnemonic} {}", rename(target)));
                }
                _ => out.push_str(rest),
            }
            out
        })
        .collect()
}

fn expected(row: &Row) -> Vec<String> {
    rename_labels(row.stl.split(" | ").map(canonical_line).collect())
}

/// The row is one whole network: its own length table, so a `65 00` in it
/// is the network's `BE`, not the block terminator.
fn decoded(row: &Row) -> Vec<String> {
    let code = bytes(row.hex);
    let table = NetworkTable {
        code_lengths: vec![code.len()],
        ..NetworkTable::default()
    };
    let decoded = decode_code(
        &code,
        &Interface::default(),
        &Blocks::default(),
        Some(&table),
    );
    // Every byte of the row is carried exactly once, whatever the text.
    assert_eq!(decoded.coverage_faults(code.len()), [], "{}", row.hex);
    let instructions = decoded.instructions;
    rename_labels(
        instructions
            .iter()
            .flat_map(|instruction| {
                let text = instruction.text();
                text.lines().map(canonical_line).collect::<Vec<_>>()
            })
            .filter(|line| !line.is_empty())
            .collect(),
    )
}

fn key(stl: &str, hex: &str) -> String {
    format!("{stl}\t{hex}")
}

#[test]
fn catalog_rows_decode_as_step7_prints_them() {
    let rows = rows();
    let known = FAILING
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut fields = line.split('\t');
            Some(key(fields.next()?, fields.next()?))
        })
        .collect::<BTreeSet<_>>();
    let mut failing = BTreeSet::new();
    let mut listing = vec!["stl\thex\trun\tdecoded".to_string()];
    let mut new_failures = Vec::new();
    for row in &rows {
        let got = decoded(row);
        if got != expected(row) {
            let key = key(row.stl, row.hex);
            let line = format!("{key}\t{}\t{}", row.run, got.join(" | "));
            if !known.contains(&key) {
                new_failures.push(line.clone());
            }
            if failing.insert(key) {
                listing.push(line);
            }
        }
    }
    let fixed = known.difference(&failing).cloned().collect::<Vec<_>>();
    let failing_rows = rows
        .iter()
        .filter(|row| failing.contains(&key(row.stl, row.hex)))
        .count();
    println!(
        "catalog: {} of {} rows match",
        rows.len() - failing_rows,
        rows.len()
    );
    // Regenerate the list after a deliberate change:
    // CATALOG_FAILING=$PWD/crates/mc7/tests/catalog_failing.tsv cargo test --test catalog
    // (the test runs in the crate directory, so give an absolute path)
    if let Ok(path) = std::env::var("CATALOG_FAILING") {
        std::fs::write(path, listing.join("\n") + "\n").expect("the failing list is writable");
        return;
    }
    assert!(
        new_failures.is_empty(),
        "rows that match STEP 7 no longer (stl, hex, run, decoded):\n{}",
        new_failures.join("\n")
    );
    assert!(
        fixed.is_empty(),
        "rows now match, remove them from catalog_failing.tsv:\n{}",
        fixed.join("\n")
    );
}

#[test]
fn every_prefix_of_every_row_decodes_without_panic() {
    for row in rows() {
        let code = bytes(row.hex);
        let table = NetworkTable {
            code_lengths: vec![code.len()],
            ..NetworkTable::default()
        };
        for end in 0..=code.len() {
            let _ = decode_with_network_table(
                &code[..end],
                &Interface::default(),
                &Blocks::default(),
                Some(&table),
            );
        }
    }
}
