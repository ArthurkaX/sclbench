use crate::{
    blocks::Blocks, decode::*, instr::Instr, interface::Interface, network::*,
    symbols::GlobalSymbols,
};
pub fn stl(code: &[u8], iface: &Interface) -> String {
    stl_with_calls(code, iface, &Blocks::default())
}

pub fn stl_with_calls(code: &[u8], iface: &Interface, blocks: &Blocks) -> String {
    render_stl(decode_with_calls(code, iface, blocks))
}

pub fn stl_with_network_table(
    code: &[u8],
    iface: &Interface,
    blocks: &Blocks,
    network_table: Option<&NetworkTable>,
) -> String {
    stl_lines(code, iface, blocks, network_table)
        .into_iter()
        .map(|line| line.text)
        .collect::<Vec<_>>()
        .join("\n")
}

/// One printed line of a listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingLine {
    /// The byte offset of the instruction in the code subblock; a network
    /// header has none of its own.
    pub offset: Option<usize>,
    pub text: String,
}

/// The listing line by line, each instruction with its byte offset.
pub fn stl_lines(
    code: &[u8],
    iface: &Interface,
    blocks: &Blocks,
    network_table: Option<&NetworkTable>,
) -> Vec<ListingLine> {
    listing(
        decode_with_network_table(code, iface, blocks, network_table),
        network_table,
        None,
    )
}

/// Decoded instructions as listing lines, a network header before each
/// network's first instruction, with the global `symbols` if there are.
pub fn listing(
    decoded: Vec<Instr>,
    network_table: Option<&NetworkTable>,
    symbols: Option<&GlobalSymbols>,
) -> Vec<ListingLine> {
    let starts = network_table.map(NetworkTable::starts).unwrap_or_default();
    let mut lines = Vec::new();
    let mut next_start = 0;
    for instr in decoded {
        while let Some(start) = starts.get(next_start).copied() {
            if start > instr.offset {
                break;
            }
            if start == instr.offset {
                lines.push(ListingLine {
                    offset: None,
                    text: "NETWORK\nTITLE =".to_string(),
                });
            }
            next_start += 1;
        }
        lines.push(ListingLine {
            offset: Some(instr.offset),
            text: format!(
                "      {}",
                match symbols {
                    Some(symbols) => instr.text_named(symbols),
                    None => instr.text(),
                }
            ),
        });
    }
    lines
}

pub(crate) fn render_stl(instructions: Vec<Instr>) -> String {
    instructions
        .into_iter()
        .map(render_instr)
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn render_instr(i: Instr) -> String {
    format!("      {}", i.text())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_headers_come_from_the_observed_boundaries() {
        let table = NetworkTable::parse(&[0x02, 0x00, 0x02, 0x00, 0x02, 0x00, 0x00, 0x00]).unwrap();
        let rendered = stl_with_network_table(
            &[0x68, 0x1d, 0x68, 0x1c, 0x65, 0x00],
            &Interface::default(),
            &Blocks::default(),
            Some(&table),
        );
        assert_eq!(
            rendered,
            "NETWORK\nTITLE =\n      SET\nNETWORK\nTITLE =\n      CLR"
        );
    }

    #[test]
    fn lines_carry_the_byte_offset_of_each_instruction() {
        let table = NetworkTable::parse(&[0x02, 0x00, 0x02, 0x00, 0x02, 0x00, 0x00, 0x00]).unwrap();
        let lines = stl_lines(
            &[0x68, 0x1d, 0x68, 0x1c, 0x65, 0x00],
            &Interface::default(),
            &Blocks::default(),
            Some(&table),
        );
        let offsets = lines.iter().map(|line| line.offset).collect::<Vec<_>>();
        assert_eq!(offsets, [None, Some(0), None, Some(2)]);
    }
}
