//! Which symbols share bytes or bits with another: `MW 104` is the bits
//! `M 104.0..M 105.7`, `MB 104`, `MB 105`, and `MD 102` and `MD 104` hold
//! it. Code naming one of them reaches the others, so a reader of one
//! needs the rest.

/// The memory areas whose addresses overlap each other by byte. `PI` and
/// `PQ` are the peripheral images, apart from `I` and `Q`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Space {
    I,
    Q,
    M,
    Pi,
    Pq,
}

/// A symbol key's place: its area and the bits it covers, from the start
/// of the area, the end excluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    space: Space,
    start: u32,
    end: u32,
}

/// How an overlapping operand lies against the one asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    /// Lies inside it: `M 104.3` in `MW 104`.
    Inside,
    /// Holds it whole: `MD 104` over `MW 104`.
    Covers,
    /// Shares some bytes: `MW 105` against `MW 104`.
    Shares,
}

impl Relation {
    pub fn word(self) -> &'static str {
        match self {
            Relation::Inside => "inside",
            Relation::Covers => "covers",
            Relation::Shares => "shares",
        }
    }
}

/// The span a symbol key such as `M 10.3`, `MB 4`, `PIW 256` covers;
/// `None` for a timer, a counter, a block or anything not byte-addressed.
pub fn span(key: &str) -> Option<Span> {
    let (area, address) = key.split_once(' ')?;
    let (space, size) = match area {
        "I" => (Space::I, 1),
        "Q" => (Space::Q, 1),
        "M" => (Space::M, 1),
        _ => {
            let (prefix, size) = area.split_at(area.len().checked_sub(1)?);
            let bits = match size {
                "B" => 8,
                "W" => 16,
                "D" => 32,
                _ => return None,
            };
            let space = match prefix {
                "I" => Space::I,
                "Q" => Space::Q,
                "M" => Space::M,
                "PI" => Space::Pi,
                "PQ" => Space::Pq,
                _ => return None,
            };
            (space, bits)
        }
    };
    let start = match (size, address.split_once('.')) {
        (1, Some((byte, bit))) => {
            let bit: u32 = bit.parse().ok().filter(|b| *b < 8)?;
            byte.parse::<u32>().ok()?.checked_mul(8)? + bit
        }
        (1, None) => return None,
        (_, None) => address.parse::<u32>().ok()?.checked_mul(8)?,
        (_, Some(_)) => return None,
    };
    Some(Span {
        space,
        start,
        end: start.checked_add(size)?,
    })
}

/// How `other` lies against `asked`; `None` when they share nothing or are
/// the same operand.
pub fn relation(asked: Span, other: Span) -> Option<Relation> {
    if asked.space != other.space || asked == other {
        return None;
    }
    if other.end <= asked.start || asked.end <= other.start {
        return None;
    }
    Some(if other.start >= asked.start && other.end <= asked.end {
        Relation::Inside
    } else if asked.start >= other.start && asked.end <= other.end {
        Relation::Covers
    } else {
        Relation::Shares
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each row: the key asked, another key, how the other lies.
    #[test]
    fn operands_overlap_by_their_bytes_and_bits() {
        use Relation::*;
        let rows = [
            ("MW 104", "M 104.0", Some(Inside)),
            ("MW 104", "M 105.7", Some(Inside)),
            ("MW 104", "M 106.0", None),
            ("MW 104", "MB 105", Some(Inside)),
            ("MW 104", "MD 102", Some(Covers)),
            ("MW 104", "MD 106", None),
            ("MW 104", "MD 105", Some(Shares)),
            ("MW 104", "MD 104", Some(Covers)),
            ("MW 104", "MW 105", Some(Shares)),
            ("MW 104", "MW 104", None),
            ("MW 104", "IW 104", None),
            ("MW 104", "MW 102", None),
            ("M 104.3", "MW 104", Some(Covers)),
            ("M 104.3", "M 104.4", None),
            ("IB 0", "I 0.7", Some(Inside)),
            ("PIW 256", "PIB 257", Some(Inside)),
            ("PIW 256", "IW 256", None),
            ("QD 4", "QW 6", Some(Inside)),
        ];
        for (asked, other, want) in rows {
            let got = relation(span(asked).unwrap(), span(other).unwrap());
            assert_eq!(got, want, "{asked} against {other}");
        }
    }

    #[test]
    fn a_key_that_is_no_byte_address_has_no_span() {
        for key in [
            "T 5", "C 3", "FB 10", "DB 5", "FC 7", "M 104", "MW 104.0", "M 1.9",
        ] {
            assert_eq!(span(key), None, "{key}");
        }
    }
}
