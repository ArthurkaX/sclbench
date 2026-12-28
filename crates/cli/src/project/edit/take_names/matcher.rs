//! Matching the taken, positional DB tree against the backup DB tree by
//! address and type, within paired parents. The matching rule lives in
//! `sclbench_mc7::db_match` so the DB merge uses the same one.

use crate::project::core::declarations::declaration_rows;
use crate::project::core::subblocks::declaration_text;
use crate::project::names::offline_names::Donors;
pub use sclbench_mc7::db_match::{Matched, Offer, match_trees};
use sclbench_mc7::layout::{self, Field};
use sclbench_s7p::{Block, BlockType};
use std::collections::BTreeMap;

pub fn backup_block(donors: &Donors, number: u32) -> Option<&Block> {
    donors
        .blocks
        .iter()
        .find(|b| b.kind == BlockType::Db && b.number == number)
}

pub fn backup_text(donor: &Block) -> Option<String> {
    declaration_text(donor)
}

pub fn backup_comments(donor: &Block, udts: &BTreeMap<u16, String>) -> BTreeMap<String, String> {
    let Some(text) = declaration_text(donor) else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    let mut open: Vec<String> = Vec::new();
    for row in declaration_rows(&text) {
        let path = match row.kind {
            crate::project::core::declarations::RowKind::Section => {
                open.clear();
                continue;
            }
            crate::project::core::declarations::RowKind::Structure => {
                open.truncate(row.depth.saturating_sub(1));
                let p = join(&open, &row.name);
                open.push(row.name.clone());
                p
            }
            crate::project::core::declarations::RowKind::Leaf => {
                open.truncate(row.depth.saturating_sub(1));
                join(&open, &row.name)
            }
        };
        if let Some(c) = crate::project::core::naming::one_line(&row.comment) {
            out.insert(path.clone(), c);
        }
        if let Some(number) = udt_number(&row.ty)
            && let Some(udt) = udts.get(&number)
        {
            let udt_comments = comments_of_text(udt);
            for (member, c) in udt_comments {
                out.entry(format!("{path}.{member}")).or_insert(c);
            }
        }
    }
    out
}

fn comments_of_text(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut open: Vec<String> = Vec::new();
    for row in declaration_rows(text) {
        match row.kind {
            crate::project::core::declarations::RowKind::Section => open.clear(),
            crate::project::core::declarations::RowKind::Structure => {
                open.truncate(row.depth.saturating_sub(1));
                open.push(row.name.clone());
            }
            crate::project::core::declarations::RowKind::Leaf => {
                open.truncate(row.depth.saturating_sub(1));
                let path = join(&open, &row.name);
                if let Some(c) = crate::project::core::naming::one_line(&row.comment) {
                    out.insert(path, c);
                }
            }
        }
    }
    out
}

fn join(open: &[String], name: &str) -> String {
    match open.is_empty() {
        true => name.to_owned(),
        false => format!("{}.{name}", open.join(".")),
    }
}

fn udt_number(ty: &str) -> Option<u16> {
    let words: Vec<&str> = ty.split_whitespace().collect();
    words.windows(2).find_map(|pair| {
        if pair[0].eq_ignore_ascii_case("UDT") {
            pair[1]
                .trim_matches(|c: char| !c.is_ascii_digit())
                .parse::<u16>()
                .ok()
        } else {
            None
        }
    })
}

pub fn old_fields(
    donor: &Block,
    donors: &Donors,
    comments: &BTreeMap<String, String>,
) -> Result<Vec<Field>, String> {
    let text = declaration_text(donor).ok_or("the backup block has no declaration text")?;
    let parsed = layout::parse_declarations_text(&text)
        .map_err(|e| format!("the backup declaration text: {e}"))?;
    if !parsed.errors.is_empty() {
        return Err(format!(
            "the backup declaration text: {}",
            parsed.errors.join("; ")
        ));
    }
    let mut fields = layout::fields(&parsed, &donors.udts)?;
    fn apply_comments(fields: &mut [Field], comments: &BTreeMap<String, String>) {
        for f in fields {
            if let Some(c) = comments.get(&f.path) {
                f.comment = Some(c.clone());
            }
            apply_comments(&mut f.children, comments);
        }
    }
    apply_comments(&mut fields, comments);
    // UDT-expanded members are old names too: unlock them for matching.
    fn unlock(fields: &mut [Field]) {
        for f in fields {
            f.locked = false;
            unlock(&mut f.children);
        }
    }
    unlock(&mut fields);
    Ok(fields)
}
