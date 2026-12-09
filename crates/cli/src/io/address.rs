//! An IO list's address column as the layer keys a symbol: `I 0.0`, `IW 256`,
//! `PQW 64`. Lists spell one address many ways: English and German
//! mnemonics (`I`/`E`, `Q`/`A`, `PIW`/`PEW`, `C`/`Z`), with and without a
//! space, IEC style (`%I0.0`, `%IX0.0`, `%QW4`), a decimal comma from a
//! spreadsheet in a German or Russian locale (`I 0,1`).

use crate::symbols::symbol_key;

/// How wide the operand is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Width {
    Bit,
    Byte,
    Word,
    Dword,
    /// A timer or counter number.
    Number,
}

impl Width {
    /// The word a template's `Type` column uses.
    pub fn as_str(self) -> &'static str {
        match self {
            Width::Bit => "bit",
            Width::Byte => "byte",
            Width::Word => "word",
            Width::Dword => "dword",
            Width::Number => "number",
        }
    }
}

/// The areas an IO list is compared in whatever it holds: the four a
/// program reads and drives, in the order a template lists them.
pub const IO_AREAS: [&str; 4] = ["I", "Q", "PI", "PQ"];

/// Mnemonics of the areas a symbol is named under: the spelling in a list,
/// the area it means, the width. German and IEC spellings share the table
/// with the English ones.
const OPERANDS: &[(&str, &str, Width)] = &[
    ("I", "I", Width::Bit),
    ("E", "I", Width::Bit),
    ("IX", "I", Width::Bit),
    ("EX", "I", Width::Bit),
    ("Q", "Q", Width::Bit),
    ("A", "Q", Width::Bit),
    ("QX", "Q", Width::Bit),
    ("AX", "Q", Width::Bit),
    ("M", "M", Width::Bit),
    ("MX", "M", Width::Bit),
    ("IB", "I", Width::Byte),
    ("EB", "I", Width::Byte),
    ("IW", "I", Width::Word),
    ("EW", "I", Width::Word),
    ("ID", "I", Width::Dword),
    ("ED", "I", Width::Dword),
    ("QB", "Q", Width::Byte),
    ("AB", "Q", Width::Byte),
    ("QW", "Q", Width::Word),
    ("AW", "Q", Width::Word),
    ("QD", "Q", Width::Dword),
    ("AD", "Q", Width::Dword),
    ("MB", "M", Width::Byte),
    ("MW", "M", Width::Word),
    ("MD", "M", Width::Dword),
    ("PIB", "PI", Width::Byte),
    ("PEB", "PI", Width::Byte),
    ("PIW", "PI", Width::Word),
    ("PEW", "PI", Width::Word),
    ("PID", "PI", Width::Dword),
    ("PED", "PI", Width::Dword),
    ("PQB", "PQ", Width::Byte),
    ("PAB", "PQ", Width::Byte),
    ("PQW", "PQ", Width::Word),
    ("PAW", "PQ", Width::Word),
    ("PQD", "PQ", Width::Dword),
    ("PAD", "PQ", Width::Dword),
    ("T", "T", Width::Number),
    ("C", "C", Width::Number),
    ("Z", "C", Width::Number),
];

/// Block kinds a symbol table also names: no IO, counted apart from the
/// addresses that are none.
const BLOCKS: &[&str] = &["OB", "FB", "FC", "DB", "SFB", "SFC", "UDT", "VAT"];

/// Why an address is no key.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A block (`FC 10`, `DB 5`): a symbol table's row, not an IO's.
    Block,
    /// Anything else, with the reason.
    Unreadable(String),
}

/// The key of `text` (`M 10.3`), or why it is none.
pub fn parse(text: &str) -> Result<String, Refusal> {
    let bad = |why: String| Refusal::Unreadable(why);
    let compact: String = text.split_whitespace().collect::<String>().to_uppercase();
    let compact = compact.trim_start_matches('%');
    if compact.is_empty() {
        return Err(bad("no address".into()));
    }
    let digits = compact
        .find(|c: char| c.is_ascii_digit())
        .ok_or_else(|| bad(format!("'{text}' has no number")))?;
    let (letters, number) = compact.split_at(digits);
    if BLOCKS.contains(&letters) {
        return Err(Refusal::Block);
    }
    let &(_, area, width) = OPERANDS
        .iter()
        .find(|(spelling, ..)| *spelling == letters)
        .ok_or_else(|| {
            bad(format!(
                "'{letters}' is no operand area (I, Q, M, PI, PQ, T, C; German E, A, PE, PA, Z)"
            ))
        })?;
    let number = number.replace(',', ".");
    let key = match (width, number.split_once('.')) {
        (Width::Bit, Some((byte, bit))) => {
            let byte = number_of(byte, 65535, text)?;
            let bit = number_of(bit, 7, text)?;
            format!("{area} {byte}.{bit}")
        }
        (Width::Bit, None) => return Err(bad(format!("'{text}' is a bit address without a bit"))),
        (_, Some(_)) => return Err(bad(format!("'{text}': only a bit address has a point"))),
        (width, None) => {
            let n = number_of(&number, 65535, text)?;
            let size = match width {
                Width::Byte => "B",
                Width::Word => "W",
                Width::Dword => "D",
                Width::Bit | Width::Number => "",
            };
            format!("{area}{size} {n}")
        }
    };
    symbol_key(&key).ok_or_else(|| bad(format!("'{text}' is no address a symbol names")))
}

fn number_of(digits: &str, max: u32, text: &str) -> Result<u32, Refusal> {
    match digits.parse::<u32>() {
        Ok(n) if n <= max => Ok(n),
        _ => Err(Refusal::Unreadable(format!(
            "'{text}': '{digits}' is no number up to {max}"
        ))),
    }
}

/// The bytes of one area an address covers, to tell whether two spellings
/// of an IO overlap (`IB 0` covers `I 0.3`, `IW 0` covers `IB 1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    area: String,
    first: u32,
    last: u32,
    bit: Option<u32>,
}

impl Span {
    /// The span of a key [`parse`] gave (or the layer's), none for another.
    pub fn of(key: &str) -> Option<Span> {
        let (operand, address) = key.split_once(' ')?;
        let (byte, bit) = match address.split_once('.') {
            Some((byte, bit)) => (byte.parse().ok()?, Some(bit.parse().ok()?)),
            None => (address.parse().ok()?, None),
        };
        let (area, length) = match operand {
            "I" | "Q" | "M" | "T" | "C" => (operand, 1),
            _ => {
                let (area, size) = operand.split_at(operand.len() - 1);
                let length = match size {
                    "B" => 1,
                    "W" => 2,
                    "D" => 4,
                    _ => return None,
                };
                (area, length)
            }
        };
        if !["I", "Q", "M", "PI", "PQ", "T", "C"].contains(&area) {
            return None;
        }
        Some(Span {
            area: area.to_owned(),
            first: byte,
            last: byte + length - 1,
            bit,
        })
    }

    /// The bytes it covers: 1, 2 or 4.
    pub fn bytes(&self) -> u32 {
        self.last + 1 - self.first
    }

    /// Whether both name a byte in common, and for two bit addresses the
    /// same bit.
    pub fn overlaps(&self, other: &Span) -> bool {
        self.area == other.area
            && self.first <= other.last
            && other.first <= self.last
            && match (self.bit, other.bit) {
                (Some(a), Some(b)) => a == b,
                _ => true,
            }
    }

    /// The area: `I`, `Q`, `M`, `PI`, `PQ`, `T` or `C`.
    pub fn area(&self) -> &str {
        &self.area
    }

    /// The first byte it covers, to sort addresses by.
    pub fn first(&self) -> u32 {
        self.first
    }

    /// The bit of a bit address, none for a byte, word or dword.
    pub fn bit(&self) -> Option<u32> {
        self.bit
    }

    /// How wide the address is.
    pub fn width(&self) -> Width {
        match (self.bit, self.last + 1 - self.first) {
            (Some(_), _) => Width::Bit,
            (None, 1) => Width::Byte,
            (None, 2) => Width::Word,
            _ => Width::Dword,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Refusal, Span, parse};

    /// (as written in a list, the key); one row per spelling.
    #[test]
    fn every_spelling_gives_the_layers_key() {
        let cases = [
            ("I 0.0", "I 0.0"),
            ("I0.0", "I 0.0"),
            ("i0.7", "I 0.7"),
            ("E 0.0", "I 0.0"),
            ("E1.3", "I 1.3"),
            ("%I0.0", "I 0.0"),
            ("%IX12.5", "I 12.5"),
            ("Q 4.1", "Q 4.1"),
            ("A 4.1", "Q 4.1"),
            ("%QX4.1", "Q 4.1"),
            ("M 10.3", "M 10.3"),
            (" M10,3 ", "M 10.3"),
            ("I 000.01", "I 0.1"),
            ("IW 256", "IW 256"),
            ("EW256", "IW 256"),
            ("%IW256", "IW 256"),
            ("IB 3", "IB 3"),
            ("EB3", "IB 3"),
            ("ID 8", "ID 8"),
            ("AW 4", "QW 4"),
            ("QW4", "QW 4"),
            ("AB 1", "QB 1"),
            ("PIW 256", "PIW 256"),
            ("PEW256", "PIW 256"),
            ("PQW 64", "PQW 64"),
            ("PAW64", "PQW 64"),
            ("MW 20", "MW 20"),
            ("MD20", "MD 20"),
            ("T 5", "T 5"),
            ("Z 3", "C 3"),
            ("C3", "C 3"),
        ];
        for (written, key) in cases {
            assert_eq!(parse(written).as_deref(), Ok(key), "{written}");
        }
    }

    #[test]
    fn what_is_no_io_address_says_why() {
        let blocks = ["FC 10", "DB5", "fb12"];
        for written in blocks {
            assert_eq!(parse(written), Err(Refusal::Block), "{written}");
        }
        let unreadable = [
            "",
            "I 0",
            "I 0.8",
            "IW 1.0",
            "X 3.1",
            "Motor",
            "I 70000.0",
            "IW",
            "I a.b",
        ];
        for written in unreadable {
            assert!(
                matches!(parse(written), Err(Refusal::Unreadable(_))),
                "{written}: {:?}",
                parse(written)
            );
        }
    }

    #[test]
    fn a_byte_covers_its_bits_and_a_word_its_bytes() {
        let span = |key: &str| Span::of(key).expect(key);
        let cases = [
            ("IB 0", "I 0.3", true),
            ("IW 0", "IB 1", true),
            ("IW 0", "IB 2", false),
            ("I 0.3", "I 0.4", false),
            ("I 0.3", "I 0.3", true),
            ("I 0.3", "Q 0.3", false),
            ("PIW 256", "PIW 256", true),
            ("PIW 256", "IW 256", false),
            ("ID 4", "IW 6", true),
            ("T 1", "T 1", true),
            ("T 1", "C 1", false),
        ];
        for (a, b, overlap) in cases {
            assert_eq!(span(a).overlaps(&span(b)), overlap, "{a} {b}");
            assert_eq!(span(b).overlaps(&span(a)), overlap, "{b} {a}");
        }
        assert_eq!(Span::of("DB 5"), None);
    }
}
