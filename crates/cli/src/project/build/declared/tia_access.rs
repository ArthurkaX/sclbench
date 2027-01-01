//! Standard (not optimized) access for the blocks written for TIA Portal. A source that says
//! nothing gets optimized access on S7-1200/1500, where the absolute addresses, `OPN` and
//! `L 8.0` of a STEP 7 program do not compile. TIA writes the same line into its own exports
//! of S7-300/400 blocks, after `TITLE`.

use std::collections::BTreeMap;

const ATTRIBUTE: &str = "S7_Optimized_Access";
const KEYWORDS: [&str; 4] = [
    "FUNCTION",
    "FUNCTION_BLOCK",
    "ORGANIZATION_BLOCK",
    "DATA_BLOCK",
];

/// Adds the line to every block of `texts` (block → file name and text) without one.
pub(in crate::project::build) fn add(texts: &mut BTreeMap<String, (String, String)>) {
    for (_, text) in texts.values_mut() {
        if let Some(at) = place(text) {
            let end = match text[..at].ends_with("\r\n") {
                true => "\r\n",
                false => "\n",
            };
            text.insert_str(at, &format!("{{ {ATTRIBUTE} := 'FALSE' }}{end}"));
        }
    }
}

/// Where the line goes: after the block's first line, or after its `TITLE`. `None` for a UDT
/// and for a text that has the attribute.
fn place(text: &str) -> Option<usize> {
    if text.contains(ATTRIBUTE) {
        return None;
    }
    let mut at = 0;
    let mut lines = text.split_inclusive('\n');
    for line in lines.by_ref() {
        at += line.len();
        if first_word(line).is_some_and(|word| KEYWORDS.contains(&word.as_str())) {
            let title = lines
                .next()
                .filter(|next| first_word(next).as_deref() == Some("TITLE"));
            return Some(at + title.map_or(0, str::len));
        }
    }
    None
}

fn first_word(line: &str) -> Option<String> {
    let line = line.trim_start_matches('\u{feff}').trim_start();
    let word = line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_');
    word.into_iter().next().map(str::to_ascii_uppercase)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn added(text: &str) -> String {
        let mut texts = BTreeMap::from([("X".to_owned(), ("X".to_owned(), text.to_owned()))]);
        add(&mut texts);
        texts.remove("X").unwrap().1
    }

    #[test]
    fn the_line_goes_after_the_header_and_its_title() {
        for (text, expected) in [
            (
                "FUNCTION FC1 : VOID\nTITLE =Motor\nVERSION : 0.1\nBEGIN\nEND_FUNCTION\n",
                "FUNCTION FC1 : VOID\nTITLE =Motor\n{ S7_Optimized_Access := 'FALSE' }\nVERSION : 0.1\nBEGIN\nEND_FUNCTION\n",
            ),
            (
                "// note\nFUNCTION_BLOCK FB2\nVAR\nEND_VAR\nEND_FUNCTION_BLOCK\n",
                "// note\nFUNCTION_BLOCK FB2\n{ S7_Optimized_Access := 'FALSE' }\nVAR\nEND_VAR\nEND_FUNCTION_BLOCK\n",
            ),
            (
                "DATA_BLOCK DB 3\r\nTITLE =\r\nSTRUCT\r\n",
                "DATA_BLOCK DB 3\r\nTITLE =\r\n{ S7_Optimized_Access := 'FALSE' }\r\nSTRUCT\r\n",
            ),
            (
                "ORGANIZATION_BLOCK OB1\nBEGIN\n",
                "ORGANIZATION_BLOCK OB1\n{ S7_Optimized_Access := 'FALSE' }\nBEGIN\n",
            ),
        ] {
            assert_eq!(added(text), expected);
        }
    }

    #[test]
    fn a_udt_and_a_block_that_says_it_stay_as_they_are() {
        for text in [
            "TYPE UDT1\nSTRUCT\nEND_STRUCT\nEND_TYPE\n",
            "FUNCTION FC1 : VOID\n{ S7_Optimized_Access := 'TRUE' }\nBEGIN\n",
        ] {
            assert_eq!(added(text), text);
        }
    }
}
