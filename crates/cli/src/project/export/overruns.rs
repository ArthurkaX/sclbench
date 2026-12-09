//! The accesses by address that lie past their DB's end, gathered for
//! INDEX.md: a reader of one block sees the comment on its line, but not
//! that a plant has such lines, and a member hidden by an overrun is easily
//! named after what the overrun does there (holdout C: a block copying past
//! the end of a DB, found by the naming agent only by hand). A computed
//! address and a DB of unknown layout are not judged.

use crate::project::view::{BlockCode, Overrun};

/// The section of INDEX.md, the blocks in the order given; empty without
/// an overrun.
pub(super) fn markdown(blocks: &[BlockCode<'_>]) -> String {
    let rows: String = blocks
        .iter()
        .flat_map(|b| b.overruns.iter().map(|o| row(&b.entry.name, o)))
        .collect();
    if rows.is_empty() {
        return rows;
    }
    format!(
        "\n### Accesses past a DB's end\n\n\
         Code reading or writing an address outside the DB, a fault of the program: the line in the block's file \
         ends `// past the end of ...`. The offsets of such code may be miscounted, so the members it touches \
         inside the DB may not be what it means: do not name them after it alone. Computed addresses are not checked.\n\n\
         | block | access | DB | DB length, bytes |\n|---|---|---|---|\n{rows}"
    )
}

fn row(block: &str, o: &Overrun) -> String {
    let symbol = o
        .symbol
        .as_ref()
        .map_or(String::new(), |s| format!(" \"{s}\""));
    format!(
        "| {block} | {} | DB{}{symbol} | {} |\n",
        o.address(),
        o.db,
        o.length
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::view::{BlockEntry, CodeKind, Language};
    use sclbench_s7p::BlockType;

    fn entry(number: u32) -> BlockEntry {
        BlockEntry {
            name: format!("FC{number}"),
            kind: BlockType::Fc,
            number,
            language: Language::Stl,
        }
    }

    fn code(entry: &BlockEntry, overruns: Vec<Overrun>) -> BlockCode<'_> {
        BlockCode {
            entry,
            kind: CodeKind::Stl,
            text: String::new(),
            overruns,
            ast: None,
        }
    }

    #[test]
    fn each_access_of_each_block_is_a_row() {
        let overrun = |area, byte, symbol: Option<&str>| Overrun {
            db: 15,
            symbol: symbol.map(str::to_owned),
            byte,
            bit: 3,
            area,
            length: 26,
        };
        let (first, clean, last) = (entry(1), entry(2), entry(3));
        let text = markdown(&[
            code(&first, vec![overrun("DBW", 26, None)]),
            code(&clean, Vec::new()),
            code(&last, vec![overrun("DBX", 30, Some("line_data"))]),
        ]);
        assert!(
            text.starts_with("\n### Accesses past a DB's end\n"),
            "{text}"
        );
        let rows = "|---|---|---|---|\n\
                    | FC1 | DB15.DBW 26 | DB15 | 26 |\n\
                    | FC3 | DB15.DBX 30.3 | DB15 \"line_data\" | 26 |\n";
        assert!(text.ends_with(rows), "{text}");
        assert_eq!(markdown(&[code(&clean, Vec::new())]), "");
    }
}
