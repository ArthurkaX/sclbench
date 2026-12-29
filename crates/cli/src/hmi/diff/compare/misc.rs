//! Languages and connections.

use super::super::model::{Connection, ConnectionDetails, Model, language_label};
use super::common::FieldPair;
use super::matching::{differing_fields, match_items};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct LanguageRow {
    pub lcid: Option<u16>,
    pub name: String,
}

impl LanguageRow {
    pub(crate) fn label(&self) -> String {
        language_label(self.lcid, &self.name)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LanguageDiff {
    pub in_both: usize,
    pub only_a: usize,
    pub only_b: usize,
    pub name_differs: usize,
    pub only_a_rows: Vec<LanguageRow>,
    pub only_b_rows: Vec<LanguageRow>,
    pub differ_rows: Vec<FieldPair>,
}

pub(super) fn compare_languages(a: &Model, b: &Model) -> LanguageDiff {
    let mut used_b = vec![false; b.languages.len()];
    let mut used_a = vec![false; a.languages.len()];
    let mut diff = LanguageDiff {
        in_both: 0,
        only_a: 0,
        only_b: 0,
        name_differs: 0,
        only_a_rows: Vec::new(),
        only_b_rows: Vec::new(),
        differ_rows: Vec::new(),
    };
    for (ai, la) in a.languages.iter().enumerate() {
        for (bi, lb) in b.languages.iter().enumerate() {
            if used_b[bi] {
                continue;
            }
            let same = match (la.lcid, lb.lcid) {
                (Some(left), Some(right)) => left == right,
                _ => la.name == lb.name,
            };
            if !same {
                continue;
            }
            used_a[ai] = true;
            used_b[bi] = true;
            diff.in_both += 1;
            if la.name != lb.name {
                diff.name_differs += 1;
                diff.differ_rows.push(FieldPair {
                    name: la.label(),
                    a: la.name.clone(),
                    b: lb.name.clone(),
                });
            }
            break;
        }
    }
    for (ai, la) in a.languages.iter().enumerate() {
        if !used_a[ai] {
            diff.only_a_rows.push(LanguageRow {
                lcid: la.lcid,
                name: la.name.clone(),
            });
        }
    }
    for (bi, lb) in b.languages.iter().enumerate() {
        if !used_b[bi] {
            diff.only_b_rows.push(LanguageRow {
                lcid: lb.lcid,
                name: lb.name.clone(),
            });
        }
    }
    diff.only_a = diff.only_a_rows.len();
    diff.only_b = diff.only_b_rows.len();
    diff
}

#[derive(Debug, Clone, Serialize)]
pub struct ConnectionRow {
    pub name: String,
    pub details: Option<ConnectionDetails>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConnectionDiffRow {
    pub name: String,
    pub fields: Vec<FieldPair>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConnectionDiff {
    pub in_both: usize,
    pub only_a: usize,
    pub only_b: usize,
    pub differs: usize,
    pub only_a_rows: Vec<ConnectionRow>,
    pub only_b_rows: Vec<ConnectionRow>,
    pub differ_rows: Vec<ConnectionDiffRow>,
}

fn connection_row(connection: &Connection) -> ConnectionRow {
    ConnectionRow {
        name: connection.name.clone(),
        details: connection.details.clone(),
    }
}

fn connection_fields(a: &ConnectionDetails, b: &ConnectionDetails) -> Vec<FieldPair> {
    differing_fields([
        (
            "device_index",
            a.device_index.to_string(),
            b.device_index.to_string(),
        ),
        (
            "network_type",
            a.network_type.to_string(),
            b.network_type.to_string(),
        ),
        (
            "plc_address",
            a.plc_address.to_string(),
            b.plc_address.to_string(),
        ),
        ("rack", a.rack.to_string(), b.rack.to_string()),
        ("slot", a.slot.to_string(), b.slot.to_string()),
    ])
}

pub(super) fn compare_connections(a: &Model, b: &Model) -> ConnectionDiff {
    let matched = match_items(
        &a.connections,
        &b.connections,
        |connection| vec![connection.name.clone()],
        |connection| vec![connection.name.clone()],
        |ca, cb| {
            let (Some(ad), Some(bd)) = (&ca.details, &cb.details) else {
                return None;
            };
            let fields = connection_fields(ad, bd);
            (!fields.is_empty()).then(|| ConnectionDiffRow {
                name: ca.name.clone(),
                fields,
            })
        },
        connection_row,
        connection_row,
    );
    ConnectionDiff {
        in_both: matched.in_both,
        only_a: matched.only_a.len(),
        only_b: matched.only_b.len(),
        differs: matched.differs.len(),
        only_a_rows: matched.only_a,
        only_b_rows: matched.only_b,
        differ_rows: matched.differs,
    }
}
