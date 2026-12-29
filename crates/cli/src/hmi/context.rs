//! The `hmi` lines of `context`: panel evidence at the addresses a block's
//! code uses, or at the address of a symbol. Long lists are capped and say
//! how many were left out; the full list is in the export.

use super::join::{
    AddressGroup, Item, PanelJoin, ProgramLayouts, QueryAddress, annotate_differences, join_panel,
    join_project, query_matches,
};
use crate::exit::Failure;
use sclbench_db::Store;
use sclbench_hmi::Address;
use serde::Serialize;
use std::path::Path;

/// How many `hmi` lines one context prints. The export has every line.
pub const CAP: usize = 20;

/// One evidence line as `context` exposes it.
#[derive(Debug, Clone, Serialize)]
pub struct ContextHit {
    pub panel: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
    pub address: String,
    pub place: String,
    pub detail: String,
    pub match_kind: String,
    pub matched: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guess: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment_addresses: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub differs: Option<String>,
}

impl ContextHit {
    pub fn line(&self) -> String {
        let mut line = format!(
            "hmi\t{}\t{}\t{}\t{}",
            self.panel, self.address, self.place, self.detail
        );
        if let Some(connection) = &self.connection {
            line += &format!("\t{connection}");
        }
        line += &format!("\t[{}: {}]", self.match_kind, self.matched);
        if let Some(guess) = &self.guess {
            line += &format!("\t{guess}");
        }
        if let Some(differs) = &self.differs {
            line += &format!("\t| {differs}");
        }
        line
    }
}

pub struct ContextHits {
    pub lines: Vec<ContextHit>,
    pub left_out: usize,
    pub differences_left_out: usize,
}

impl ContextHits {
    pub fn empty() -> Self {
        ContextHits {
            lines: Vec::new(),
            left_out: 0,
            differences_left_out: 0,
        }
    }
}

fn hit(group: &AddressGroup, item: &Item, multi: bool) -> ContextHit {
    ContextHit {
        panel: item.panel.clone(),
        connection: match multi {
            true => Some(
                group
                    .connection
                    .clone()
                    .unwrap_or_else(|| "connection ?".to_owned()),
            ),
            false => None,
        },
        address: group.address.clone(),
        place: item.place.clone(),
        detail: item.detail.clone(),
        match_kind: group.match_kind.label().to_owned(),
        matched: group.matched.clone(),
        guess: item.guess.clone(),
        comment: item.comment.clone(),
        comment_addresses: item.comment_addresses,
        differs: item.differs.clone(),
    }
}

fn collect<P: ProgramLayouts + ?Sized>(
    path: &Path,
    program: &P,
    queries: &[QueryAddress],
    cap: usize,
) -> Result<ContextHits, Failure> {
    if !super::is_store(path) {
        return Ok(ContextHits::empty());
    }
    let store = Store::open(path).map_err(|e| Failure::input(e.to_string()))?;
    let originals = store
        .hmi_originals()
        .map_err(|e| Failure::input(e.to_string()))?;
    if originals.is_empty() || queries.is_empty() {
        return Ok(ContextHits {
            lines: Vec::new(),
            left_out: 0,
            differences_left_out: 0,
        });
    }
    let mut joins = Vec::new();
    for panel in &originals {
        let bytes = store
            .hmi_original_bytes(panel.id)
            .map_err(|e| Failure::input(e.to_string()))?
            .ok_or_else(|| Failure::input(format!("kept panel {} is missing", panel.name)))?;
        let join: PanelJoin = match panel.kind {
            sclbench_db::OriginalKind::HmiPanel => {
                let data = sclbench_hmi::parse(&bytes)
                    .map_err(|e| Failure::input(format!("kept panel {}: {e}", panel.name)))?;
                join_panel(&panel.name, &data, program)
            }
            sclbench_db::OriginalKind::HmiProject => {
                let data = sclbench_hmi::wincc::parse(&bytes)
                    .map_err(|e| Failure::input(format!("kept panel {}: {e}", panel.name)))?;
                join_project(&panel.name, &data, program)
            }
            _ => continue,
        };
        joins.push(join);
    }
    annotate_differences(&mut joins);
    let mut hits = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for join in &joins {
        for group in &join.groups {
            if !queries.iter().any(|q| query_matches(group, q)) {
                continue;
            }
            for item in &group.items {
                let line = hit(group, item, join.multi_connection);
                let key = (
                    line.panel.clone(),
                    line.connection.clone().unwrap_or_default(),
                    line.address.clone(),
                    line.place.clone(),
                    line.detail.clone(),
                );
                if seen.insert(key) {
                    hits.push(line);
                }
            }
        }
    }
    let left_out = hits.len().saturating_sub(cap);
    let differences_left_out = hits
        .iter()
        .skip(cap.min(hits.len()))
        .filter(|hit| hit.differs.is_some())
        .count();
    hits.truncate(cap);
    Ok(ContextHits {
        lines: hits,
        left_out,
        differences_left_out,
    })
}

/// Evidence at the addresses block `name`'s code uses; a DB block asks all
/// evidence in that DB.
pub fn block<P: ProgramLayouts + ?Sized>(
    path: &Path,
    program: &P,
    name: &str,
    cap: usize,
) -> Result<ContextHits, Failure> {
    let queries = program.block_queries(name);
    collect(path, program, &queries, cap)
}

/// Evidence at a symbol's address. `key` is the symbol table's spelling
/// (`M 10.3`, `MW 20`, `DB 15`).
pub fn symbol<P: ProgramLayouts + ?Sized>(
    path: &Path,
    program: &P,
    key: &str,
    cap: usize,
) -> Result<ContextHits, Failure> {
    let Some(query) = symbol_query(key) else {
        return Ok(ContextHits::empty());
    };
    collect(path, program, &[query], cap)
}

fn symbol_query(key: &str) -> Option<QueryAddress> {
    let mut parts = key.split_whitespace();
    let area = parts.next()?;
    let address = parts.next()?;
    if area == "DB" {
        return address.parse::<u16>().ok().map(QueryAddress::Db);
    }
    let (byte, bit, width_bits) = match address.split_once('.') {
        Some((byte, bit)) => (byte.parse::<u16>().ok()?, bit.parse::<u8>().ok()?, 1u16),
        None => {
            let byte = address.parse::<u16>().ok()?;
            let width = match area {
                "MB" | "IB" | "QB" | "PIB" | "PQB" => 8,
                "MW" | "IW" | "QW" | "PIW" | "PQW" => 16,
                "MD" | "ID" | "QD" | "PID" | "PQD" => 32,
                _ => 16,
            };
            (byte, 0, width)
        }
    };
    let hmi_area = match area {
        "M" | "MB" | "MW" | "MD" => sclbench_hmi::Area::Memory,
        "I" | "IB" | "IW" | "ID" => sclbench_hmi::Area::Input,
        "Q" | "QB" | "QW" | "QD" => sclbench_hmi::Area::Output,
        "PIB" | "PIW" | "PID" => sclbench_hmi::Area::PeripheralInput,
        "PQB" | "PQW" | "PQD" => sclbench_hmi::Area::PeripheralOutput,
        "T" => sclbench_hmi::Area::Timer,
        "C" => sclbench_hmi::Area::Counter,
        _ => return None,
    };
    Some(QueryAddress::Address(Address {
        area: hmi_area,
        byte,
        bit: u16::from(bit),
        width_bits,
        elements: 1,
        sub_type: 0,
    }))
}
