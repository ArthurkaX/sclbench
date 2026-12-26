//! `patch.txt` and `order.txt` as a write from sclbench reads them (`ops::import_build::order`):
//! a merged build's (`copy-other`, `generate-other`, merge build's first line) is
//! refused whole, as it needs the upload beside the offline project.

use crate::ops::import_build::order::Order;
pub use crate::ops::import_build::order::{How, Line};

/// The lines of an order file; a merged build's is refused with its first such line.
pub fn parse(text: &str) -> Result<Vec<Line>, String> {
    let order = Order::read(text);
    if order.merged {
        return Err("a merged build (sclbench merge build)".into());
    }
    if let Some(first) = order.of_merge().first() {
        return Err(format!("a merged build ({first})"));
    }
    Ok(order.lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_verb_of_a_patch() {
        let text = "SFC20\tlibrary\r\nUDT4\tcopy\r\nFC1\tgenerate\r\nFB5\tfb5_Speed.scl\r\n\
                    DB5\tdb5.awl\toriginal\r\nFC9\trestore\r\nnames\tFB5\tx\r\n\r\n";
        let lines = parse(text).unwrap();
        let hows: Vec<(&str, &How)> = lines.iter().map(|l| (l.block.as_str(), &l.how)).collect();
        assert_eq!(
            hows,
            [
                ("SFC20", &How::Library),
                ("UDT4", &How::Copy),
                ("FC1", &How::Generate),
                (
                    "FB5",
                    &How::Source {
                        file: "fb5_Speed.scl".into(),
                        put_back: false
                    }
                ),
                (
                    "DB5",
                    &How::Source {
                        file: "db5.awl".into(),
                        put_back: true
                    }
                ),
                ("FC9", &How::Restore),
            ]
        );
        assert_eq!(lines[3].source_name(), Some("fb5_Speed"));
        assert_eq!(lines[1].source_name(), None);
    }

    #[test]
    fn a_merged_build_is_refused() {
        let table = [
            (
                "# sclbench merge build of x\nFB1\tfb1.scl\n",
                "a merged build (sclbench merge build)",
            ),
            (
                "FB1\tfb1.scl\nFC2\tcopy-other\n",
                "a merged build (FC2 copy-other)",
            ),
        ];
        for (text, want) in table {
            assert_eq!(parse(text).unwrap_err(), want, "{text}");
        }
        assert!(parse("UDT3\tudt3.awl\r\nFC211\tfc211.scl\r\nUDT3\tdrop\r\n").is_ok());
    }
}
