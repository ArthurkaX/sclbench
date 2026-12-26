//! Declared types as declaration texts write them (`name : TYPE;`): one
//! parser instead of substring tests, which took a symbol such as
//! `"StructBuf"` for a STRUCT.

use sclbench_decl::find_code;

use crate::datatype::DataType;

/// A type as a declaration line writes it, before any layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclaredType {
    /// `STRUCT`: members follow on the next lines.
    Struct,
    /// `ARRAY [a..b, c..d] OF element`.
    Array {
        bounds: Vec<(i32, i32)>,
        element: Option<Box<DeclaredType>>,
    },
    Udt(u16),
    Fb(u16),
    Sfb(u16),
    /// `STRING` or `STRING [n]`.
    String(Option<u16>),
    /// A quoted symbol.
    Symbol(String),
    /// Any other keyword, upper-cased.
    Keyword(String),
}

impl DeclaredType {
    /// Parses the type part of a declaration; an initial value (`:=`), the
    /// closing `;` and a `//` comment after it are ignored.
    pub fn parse(text: &str) -> Self {
        let text = split_comment(text).0;
        let end = [":=", ";"]
            .map(|mark| find_code(text.as_bytes(), mark.as_bytes()))
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(text.len());
        let text = text[..end].trim();
        if let Some(symbol) = text
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
        {
            return Self::Symbol(symbol.to_owned());
        }
        let upper = text.to_ascii_uppercase();
        // The keyword ends at a space or at the bracket of `ARRAY[` and
        // `STRING[`.
        let split = upper.find([' ', '[']).unwrap_or(upper.len());
        let (keyword, rest) = (&upper[..split], &text[split..]);
        let number = || rest.trim().parse().ok();
        match keyword {
            "STRUCT" if rest.is_empty() => Self::Struct,
            "UDT" => number().map_or_else(|| Self::Keyword(upper.clone()), Self::Udt),
            "FB" => number().map_or_else(|| Self::Keyword(upper.clone()), Self::Fb),
            "SFB" => number().map_or_else(|| Self::Keyword(upper.clone()), Self::Sfb),
            "STRING" => Self::String(bracketed(rest).and_then(|n| n.trim().parse().ok())),
            "ARRAY" => array(rest),
            _ => Self::Keyword(upper),
        }
    }

    /// The data type a keyword declares (`INT`, `TIME_OF_DAY`, `POINTER`...),
    /// the spellings `DataType::declaration_name` writes. `TOD` is STEP 7's
    /// short form of `TIME_OF_DAY`. Composite types, `FB n`, symbols and
    /// unknown keywords have no single `DataType`: `None`.
    pub fn data_type(&self) -> Option<DataType> {
        let Self::Keyword(keyword) = self else {
            return None;
        };
        Some(match keyword.as_str() {
            "BOOL" => DataType::Bool,
            "BYTE" => DataType::Byte,
            "CHAR" => DataType::Char,
            "WORD" => DataType::Word,
            "INT" => DataType::Int,
            "DWORD" => DataType::DWord,
            "DINT" => DataType::DInt,
            "REAL" => DataType::Real,
            "DATE" => DataType::Date,
            "TIME_OF_DAY" | "TOD" => DataType::TimeOfDay,
            "TIME" => DataType::Time,
            "S5TIME" => DataType::S5Time,
            "DATE_AND_TIME" => DataType::DateAndTime,
            "ANY" => DataType::Any,
            "POINTER" => DataType::Pointer,
            "BLOCK_FB" => DataType::BlockFb,
            "BLOCK_FC" => DataType::BlockFc,
            "BLOCK_DB" => DataType::BlockDb,
            "BLOCK_SDB" => DataType::BlockSdb,
            "COUNTER" => DataType::Counter,
            "TIMER" => DataType::Timer,
            _ => return None,
        })
    }

    /// Whether this declaration opens a member list.
    pub fn opens_struct(&self) -> bool {
        match self {
            Self::Struct => true,
            Self::Array {
                element: Some(element),
                ..
            } => matches!(element.as_ref(), Self::Struct),
            _ => false,
        }
    }
    /// Returns a directly referenced UDT, including an array element UDT.
    pub fn udt(&self) -> Option<u16> {
        match self {
            Self::Udt(n) => Some(*n),
            Self::Array {
                element: Some(e), ..
            } => e.udt(),
            _ => None,
        }
    }
}

/// The line before its `//` comment, and the comment from its `//` on. A
/// `//` inside a string or a quoted symbol is text (`sclbench_decl`'s lexer).
pub fn split_comment(line: &str) -> (&str, &str) {
    let at = find_code(line.as_bytes(), b"//");
    line.split_at(at.unwrap_or(line.len()))
}

/// The text between the first `[` and the `]` after it.
fn bracketed(text: &str) -> Option<&str> {
    let (_, inner) = text.split_once('[')?;
    Some(inner.split_once(']')?.0)
}

/// `[a..b, c..d] OF element` after `ARRAY`. STEP 7 may break the line
/// after the bounds or after `OF`; the element is then `None`.
fn array(rest: &str) -> DeclaredType {
    let bounds = bracketed(rest)
        .into_iter()
        .flat_map(|inner| inner.split(','))
        .filter_map(|dimension| {
            let (lower, upper) = dimension.split_once("..")?;
            Some((lower.trim().parse().ok()?, upper.trim().parse().ok()?))
        })
        .collect();
    let element = rest
        .split_once(']')
        .map_or(rest, |(_, after)| after)
        .trim()
        .split_at_checked(2)
        .filter(|(of, _)| of.eq_ignore_ascii_case("OF"))
        .map(|(_, element)| element.trim())
        .filter(|element| !element.is_empty())
        .map(|element| Box::new(DeclaredType::parse(element)));
    DeclaredType::Array { bounds, element }
}

/// Every index of an ARRAY with `bounds`, in storage order (the last
/// dimension runs fastest), one at a time: a declaration text may name
/// more elements than any area holds (`ARRAY [1..60000, 1..60000]`), so
/// they are never collected before what reads them stops. No index for a
/// dimension that runs backwards; one empty index for no dimension.
pub fn array_indices(bounds: &[(i32, i32)]) -> ArrayIndices {
    let next = bounds
        .iter()
        .all(|(lower, upper)| lower <= upper)
        .then(|| bounds.iter().map(|(lower, _)| *lower).collect());
    ArrayIndices {
        bounds: bounds.to_vec(),
        next,
    }
}

/// The iterator of [`array_indices`].
#[derive(Debug, Clone)]
pub struct ArrayIndices {
    bounds: Vec<(i32, i32)>,
    next: Option<Vec<i32>>,
}

impl Iterator for ArrayIndices {
    type Item = Vec<i32>;

    fn next(&mut self) -> Option<Vec<i32>> {
        let current = self.next.take()?;
        let mut following = current.clone();
        // The last dimension not at its upper bound steps on, every later
        // one starts again at its lower bound; none left: that was the last.
        let step = (0..following.len())
            .rev()
            .find(|&d| following[d] < self.bounds[d].1);
        if let Some(d) = step {
            following[d] += 1;
            for (index, (lower, _)) in following[d + 1..].iter_mut().zip(&self.bounds[d + 1..]) {
                *index = *lower;
            }
            self.next = Some(following);
        }
        Some(current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn array_indices_run_the_last_dimension_fastest() {
        type Case = (&'static [(i32, i32)], &'static [&'static [i32]]);
        let cases: [Case; 6] = [
            (&[(1, 3)], &[&[1], &[2], &[3]]),
            (&[(0, 1), (-1, 0)], &[&[0, -1], &[0, 0], &[1, -1], &[1, 0]]),
            (&[(5, 5), (2, 3), (0, 0)], &[&[5, 2, 0], &[5, 3, 0]]),
            (&[(2, 1)], &[]),
            (&[(0, 1), (3, 2)], &[]),
            (&[], &[&[]]),
        ];
        for (bounds, want) in cases {
            let got: Vec<Vec<i32>> = array_indices(bounds).collect();
            assert_eq!(got, want, "{bounds:?}");
        }
    }

    /// The indices are made one at a time: the first ones of an array no
    /// area holds come at once, as only what is taken is made.
    #[test]
    fn array_indices_are_lazy() {
        let mut huge = array_indices(&[(i32::MIN, i32::MAX), (i32::MIN, i32::MAX)]);
        assert_eq!(huge.next(), Some(vec![i32::MIN, i32::MIN]));
        assert_eq!(huge.next(), Some(vec![i32::MIN, i32::MIN + 1]));
        let mut last = array_indices(&[(i32::MAX - 1, i32::MAX)]);
        assert_eq!(last.by_ref().count(), 2);
        assert_eq!(last.next(), None);
    }

    #[test]
    fn a_comment_starts_at_a_double_slash_outside_quotes() {
        let cases = [
            ("a : INT; // n", ("a : INT; ", "// n")),
            (
                "s : STRING[9] := 'x//y'; // u",
                ("s : STRING[9] := 'x//y'; ", "// u"),
            ),
            (
                "s : STRING[9] := 'it$'s//'; //",
                ("s : STRING[9] := 'it$'s//'; ", "//"),
            ),
            ("m : \"a//b\";", ("m : \"a//b\";", "")),
            ("b : BOOL; // it's", ("b : BOOL; ", "// it's")),
        ];
        for (line, want) in cases {
            assert_eq!(split_comment(line), want, "{line}");
        }
    }

    #[test]
    fn parses_declared_types() {
        let cases = [
            ("STRUCT", DeclaredType::Struct),
            ("struct", DeclaredType::Struct),
            (
                "ARRAY [1..4] OF INT",
                DeclaredType::Array {
                    bounds: vec![(1, 4)],
                    element: Some(Box::new(DeclaredType::Keyword("INT".into()))),
                },
            ),
            (
                "ARRAY [0..1, 1..3] OF STRUCT",
                DeclaredType::Array {
                    bounds: vec![(0, 1), (1, 3)],
                    element: Some(Box::new(DeclaredType::Struct)),
                },
            ),
            (
                "ARRAY [1..2] OF",
                DeclaredType::Array {
                    bounds: vec![(1, 2)],
                    element: None,
                },
            ),
            (
                "ARRAY[1..2] OF UDT 7",
                DeclaredType::Array {
                    bounds: vec![(1, 2)],
                    element: Some(Box::new(DeclaredType::Udt(7))),
                },
            ),
            ("UDT 1100", DeclaredType::Udt(1100)),
            ("FB 3", DeclaredType::Fb(3)),
            ("SFB 4", DeclaredType::Sfb(4)),
            ("STRING", DeclaredType::String(None)),
            ("STRING [25 ]", DeclaredType::String(Some(25))),
            ("\"StructBuf\"", DeclaredType::Symbol("StructBuf".into())),
            ("\"StringTab\"", DeclaredType::Symbol("StringTab".into())),
            (
                "DATE_AND_TIME",
                DeclaredType::Keyword("DATE_AND_TIME".into()),
            ),
            ("POINTER", DeclaredType::Keyword("POINTER".into())),
            ("INT", DeclaredType::Keyword("INT".into())),
            ("int := 5; // count", DeclaredType::Keyword("INT".into())),
            ("Struct ;", DeclaredType::Struct),
            ("UDT x", DeclaredType::Keyword("UDT X".into())),
            ("udt 9", DeclaredType::Udt(9)),
            (
                "array [1 .. 3 ] of \"Motor\"",
                DeclaredType::Array {
                    bounds: vec![(1, 3)],
                    element: Some(Box::new(DeclaredType::Symbol("Motor".into()))),
                },
            ),
            ("STRUCTURE", DeclaredType::Keyword("STRUCTURE".into())),
            // `;` and `:=` inside a symbol or a string end nothing
            ("\"a;b\"", DeclaredType::Symbol("a;b".into())),
            ("\"a:=b\" ;", DeclaredType::Symbol("a:=b".into())),
            (
                "ARRAY [1..2] OF \"a;b\";",
                DeclaredType::Array {
                    bounds: vec![(1, 2)],
                    element: Some(Box::new(DeclaredType::Symbol("a;b".into()))),
                },
            ),
            ("STRING [9] := 'x;y';", DeclaredType::String(Some(9))),
        ];
        for (text, expected) in cases {
            assert_eq!(DeclaredType::parse(text), expected, "{text}");
        }
    }

    #[test]
    fn keywords_name_data_types() {
        let cases = [
            ("BOOL", Some(DataType::Bool)),
            ("BYTE", Some(DataType::Byte)),
            ("CHAR", Some(DataType::Char)),
            ("WORD", Some(DataType::Word)),
            ("INT", Some(DataType::Int)),
            ("DWORD", Some(DataType::DWord)),
            ("DINT", Some(DataType::DInt)),
            ("REAL", Some(DataType::Real)),
            ("DATE", Some(DataType::Date)),
            ("TIME_OF_DAY", Some(DataType::TimeOfDay)),
            ("TOD", Some(DataType::TimeOfDay)),
            ("TIME", Some(DataType::Time)),
            ("S5TIME", Some(DataType::S5Time)),
            ("DATE_AND_TIME", Some(DataType::DateAndTime)),
            ("ANY", Some(DataType::Any)),
            ("POINTER", Some(DataType::Pointer)),
            ("BLOCK_FB", Some(DataType::BlockFb)),
            ("BLOCK_FC", Some(DataType::BlockFc)),
            ("BLOCK_DB", Some(DataType::BlockDb)),
            ("BLOCK_SDB", Some(DataType::BlockSdb)),
            ("COUNTER", Some(DataType::Counter)),
            ("TIMER", Some(DataType::Timer)),
            ("int", Some(DataType::Int)),
            ("STRING [4]", None),
            ("STRUCT", None),
            ("ARRAY [1..2] OF INT", None),
            ("FB 4", None),
            ("\"INT\"", None),
            ("MOTOR", None),
            ("", None),
        ];
        for (text, expected) in cases {
            assert_eq!(DeclaredType::parse(text).data_type(), expected, "{text}");
        }
    }
}
