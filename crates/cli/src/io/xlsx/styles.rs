//! The cell styles and number formats of a workbook, enough to tell a date
//! cell from a plain number.

use roxmltree::{Document, Node};
use std::collections::BTreeMap;

/// Built-in number formats Excel uses for dates and times.
const BUILTIN_DATES: &[u32] = &[
    14, 15, 16, 17, 18, 19, 20, 21, 22, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 45, 46, 47, 50, 51,
    52, 53, 54, 55, 56, 57, 58,
];

/// Whether `code` is a date/time number format.
pub(super) fn date_format(code: &str) -> bool {
    let mut cleaned = String::new();
    let mut chars = code.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                for q in chars.by_ref() {
                    if q == '"' {
                        break;
                    }
                }
            }
            '\\' | '_' | '*' => {
                chars.next();
            }
            '[' => {
                for b in chars.by_ref() {
                    if b == ']' {
                        break;
                    }
                }
            }
            c => cleaned.push(c.to_ascii_lowercase()),
        }
    }
    // `m` is a month or minutes, alone too (`mmmm`); `General` has none of these
    cleaned
        .chars()
        .any(|c| matches!(c, 'y' | 'd' | 'h' | 's' | 'm'))
}

/// The `cellXfs` style index to whether its number format is a date.
#[derive(Debug, Default)]
pub(super) struct Styles {
    dates: Vec<bool>,
}

impl Styles {
    pub(super) fn parse(xml: &str) -> Self {
        let Ok(doc) = Document::parse(xml) else {
            return Styles::default();
        };
        let mut custom = BTreeMap::<u32, bool>::new();
        for node in doc.descendants().filter(|n| n.is_element()) {
            if node.tag_name().name() == "numFmt"
                && let (Some(id), Some(code)) = (
                    attr(node, "numFmtId").and_then(|v| v.parse::<u32>().ok()),
                    attr(node, "formatCode"),
                )
            {
                custom.insert(id, date_format(code));
            }
        }
        let mut dates = Vec::new();
        if let Some(list) = doc
            .descendants()
            .find(|n| n.is_element() && n.tag_name().name() == "cellXfs")
        {
            for xf in list
                .children()
                .filter(|n| n.is_element() && n.tag_name().name() == "xf")
            {
                let id = attr(xf, "numFmtId")
                    .and_then(|v| v.parse::<u32>().ok())
                    .unwrap_or(0);
                let date = custom
                    .get(&id)
                    .copied()
                    .unwrap_or_else(|| BUILTIN_DATES.contains(&id));
                dates.push(date);
            }
        }
        Styles { dates }
    }

    pub(super) fn is_date(&self, style: Option<&str>) -> bool {
        let index = style.and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
        self.dates.get(index).copied().unwrap_or(false)
    }
}

/// An attribute by local name (namespace prefixes do not matter here).
pub(super) fn attr<'a>(node: Node<'a, 'a>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name() == name)
        .map(|a| a.value())
}
