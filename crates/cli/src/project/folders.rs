//! `sclbench project folders`: the S7 program folders and their counts.

use crate::{exit::Failure, text::text};
use std::path::Path;

pub fn run(project: &Path, json: bool) -> Result<(), Failure> {
    let p = super::open(project)?;
    if json {
        let rows = p
            .folders
            .iter()
            .map(|f| {
                serde_json::json!({
                    "id": f.id, "name": text(&f.name, "windows-1251").trim(),
                    "counts": f.counts, "deleted": f.deleted
                })
            })
            .collect::<Vec<_>>();
        outln!("{}", serde_json::Value::from(rows))?;
    } else {
        for f in &p.folders {
            outln!(
                "{}{} {} {:?}",
                f.id,
                if f.deleted { " [deleted]" } else { "" },
                String::from_utf8_lossy(&f.name),
                f.counts
            )?;
        }
    }
    Ok(())
}
