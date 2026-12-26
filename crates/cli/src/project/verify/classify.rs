//! Step 5: the status of a block and the class of its difference.
//!
//! The oracle is often an absolute export while decoded output can carry
//! positional interface names and symbols. The `naming` class collapses
//! only those known presentation differences; DB classes separate a wrong
//! layout from wrong values in the right layout.

use sclbench_mc7::Interface;
use sclbench_mc7::section_names;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Equal,
    Different,
    MissingOracle,
    /// The oracle is a know-how protected block: STEP 7 writes its source
    /// without the code, so there is nothing to compare.
    Protected,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Self::Equal => "equal",
            Self::Different => "different",
            Self::MissingOracle => "missing_oracle",
            Self::Protected => "protected",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Every line equal.
    Exact,
    /// Equal once local names, symbols, jump kinds and DB value names are
    /// masked.
    Naming,
    /// Anything else.
    Content,
    /// A DB with the right member paths and types but other values.
    Values,
    /// A DB whose member paths or value types differ.
    Layout,
    MissingOracle,
    Protected,
}

impl Class {
    pub const ALL: [Self; 7] = [
        Self::Exact,
        Self::Naming,
        Self::Content,
        Self::Values,
        Self::Layout,
        Self::MissingOracle,
        Self::Protected,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Naming => "naming",
            Self::Content => "content",
            Self::Values => "values",
            Self::Layout => "layout",
            Self::MissingOracle => "missing_oracle",
            Self::Protected => "protected",
        }
    }
}

pub struct Verdict {
    pub status: Status,
    pub class: Class,
}

/// Both normalized sides of one block.
pub struct Sides<'a> {
    pub is_db: bool,
    /// The oracle unit text, before symbols and normalization.
    pub reference: Option<&'a str>,
    pub interface: &'a Interface,
    pub left: &'a [String],
    pub right: &'a [String],
    pub difference: Option<usize>,
}

pub fn classify(sides: &Sides) -> Verdict {
    let Some(reference) = sides.reference else {
        return Verdict {
            status: Status::MissingOracle,
            class: Class::MissingOracle,
        };
    };
    if sides.difference.is_none() {
        return Verdict {
            status: Status::Equal,
            class: Class::Exact,
        };
    }
    if sides.left.is_empty() && hides_code(reference) {
        return Verdict {
            status: Status::Protected,
            class: Class::Protected,
        };
    }
    let same_length = sides.left.len() == sides.right.len();
    let pairs = || sides.left.iter().zip(sides.right);
    let db_same_shape = sides.is_db
        && same_length
        && pairs().all(|(a, b)| {
            matches!((db_shape(a), db_shape(b)), (Some(a), Some(b)) if a.path == b.path && a.value_type == b.value_type)
        });
    let db_values_differ = db_same_shape
        && pairs().any(|(a, b)| {
            db_shape(a)
                .zip(db_shape(b))
                .is_some_and(|(a, b)| a.value != b.value)
        });
    let class = if sides.is_db && !db_same_shape {
        Class::Layout
    } else if db_values_differ {
        Class::Values
    } else if same_length && {
        let naming = NamingKey::new(reference, sides.interface);
        pairs().all(|(a, b)| naming.key(a) == naming.key(b))
    } {
        Class::Naming
    } else {
        Class::Content
    };
    Verdict {
        status: Status::Different,
        class,
    }
}

/// A know-how protected block: `KNOW_HOW_PROTECT` among the header lines
/// before the declarations or the code.
fn hides_code(reference: &str) -> bool {
    reference
        .lines()
        .map(str::trim)
        .take_while(|line| !line.starts_with("VAR") && *line != "BEGIN")
        .any(|line| line == "KNOW_HOW_PROTECT")
}

/// A line with its presentation masked: local names resolved to their
/// slot, other names numbered by position, jump kinds unified, and the
/// target of an assignment hidden.
struct NamingKey<'a> {
    /// Oracle interface names to the decoder's positional names.
    aliases: BTreeMap<String, String>,
    interface: &'a Interface,
}

impl<'a> NamingKey<'a> {
    /// Pairs the oracle's declared names with the decoder's positional
    /// names, section by section and in order.
    fn new(reference: &str, interface: &'a Interface) -> Self {
        let actual = section_names(reference);
        let positional = section_names(&interface.var_sections());
        let mut aliases = BTreeMap::new();
        for (section, names) in actual {
            if let Some(slots) = positional.get(&section) {
                for (actual, slot) in names.iter().zip(slots) {
                    aliases.insert(actual.clone(), slot.clone());
                }
            }
        }
        Self { aliases, interface }
    }

    fn key(&self, line: &str) -> String {
        let value = self.resolve_named_locals(line.to_string());
        let value = absolute_locals(value);
        let value = mask_names(value);
        let mut value = value
            .replace("JNB ", "JUMP ")
            .replace("JCN ", "JUMP ")
            .replace("JC ", "JUMP ")
            .replace("JU ", "JUMP ")
            .replace("JCB ", "JUMP ")
            .replace("JBI ", "JUMP ")
            .replace("JNBI ", "JUMP ");
        if let Some((_, rhs)) = value.split_once(":=") {
            value = format!("<LHS> := {rhs}");
        }
        value
    }

    /// Resolves `#name` through this block's SSBPART layout. Absolute local
    /// operands use the same byte/bit address, so a wrong positional suffix
    /// cannot normalize away.
    fn resolve_named_locals(&self, mut value: String) -> String {
        let source_tokens = value
            .split_whitespace()
            .map(str::to_string)
            .collect::<Vec<_>>();
        for token in source_tokens {
            let local = token.trim_matches(|ch: char| !ch.is_ascii_alphanumeric() && ch != '#');
            let Some(name) = local.strip_prefix("#") else {
                continue;
            };
            let alias = self.aliases.get(&name.to_ascii_uppercase());
            let canonical_name = alias.map(String::as_str).unwrap_or(name);
            if let Some(address) = self.interface.local_address_for_name(canonical_name) {
                let (offset, bit) = (address.offset, address.bit);
                let suffix = bit.map_or_else(String::new, |bit| format!(".{bit}"));
                value = value.replace(&format!("#{name}"), &format!("<LOCAL:{offset}{suffix}>"));
            } else if let Some(positional) = alias {
                value = value.replace(&format!("#{name}"), &format!("#{positional}"));
            }
        }
        value
    }
}

/// Canonicalizes absolute local byte/word/dword and bare local bit operands
/// to their byte/bit slot.
fn absolute_locals(mut value: String) -> String {
    let tokens = value
        .split_whitespace()
        .map(str::to_string)
        .collect::<Vec<_>>();
    for pair in tokens.windows(2) {
        let width = pair[0].trim_start_matches(|ch: char| !ch.is_ascii_alphabetic());
        let offset_text = pair[1].trim_matches(|ch: char| !ch.is_ascii_digit());
        if matches!(width, "LB" | "LW" | "LD")
            && let Ok(offset) = offset_text.parse::<u16>()
        {
            value = value.replace(
                &format!("{width} {}", offset_text),
                &format!("<LOCAL:{offset}>"),
            );
        }
        if pair[0] == "L"
            && let Some((byte, bit)) = pair[1].split_once('.')
            && let (Ok(byte), Ok(bit)) = (byte.parse::<u16>(), bit.parse::<u8>())
        {
            value = value.replace(&format!("L {}", pair[1]), &format!("<LOCAL:{byte}.{bit}>"));
        }
    }
    value
}

/// Replaces every local, symbol or label name with its token position.
fn mask_names(mut value: String) -> String {
    let tokens = value
        .split_whitespace()
        .map(str::to_string)
        .collect::<Vec<_>>();
    for (index, token) in tokens.iter().enumerate() {
        if token.starts_with('#') || token.starts_with('"') || token.starts_with('_') {
            value = value.replace(token, &format!("<NAME{index}>"));
        }
    }
    value
}

/// A DB value line reduced to its shape: the member path with names and
/// index digits masked, and the kind of literal assigned.
struct DbShape {
    path: String,
    value_type: String,
    value: String,
}

fn db_shape(line: &str) -> Option<DbShape> {
    let (lhs, rhs) = line.split_once(":=")?;
    let rhs = rhs.trim();
    Some(DbShape {
        path: path_shape(lhs),
        value_type: value_type(rhs),
        value: rhs.to_string(),
    })
}

/// `A.B[12].C` → `N.N[0].N`.
fn path_shape(lhs: &str) -> String {
    let mut path = String::new();
    let mut in_index = false;
    let mut in_identifier = false;
    let mut index_digit = false;
    for ch in lhs.chars() {
        if ch == '[' {
            in_index = true;
            in_identifier = false;
            index_digit = false;
            path.push('[');
        } else if ch == ']' {
            in_index = false;
            in_identifier = false;
            path.push(']');
        } else if in_index && ch.is_ascii_digit() {
            if !index_digit {
                path.push('0');
                index_digit = true;
            }
        } else if ch.is_ascii_alphanumeric() || ch == '_' {
            if !in_index && !in_identifier {
                path.push('N');
            }
            in_identifier = !in_index;
        } else {
            in_identifier = false;
            path.push(ch);
        }
    }
    path
}

fn value_type(rhs: &str) -> String {
    if rhs == "TRUE" || rhs == "FALSE" {
        "BOOL".to_string()
    } else if ["B#16#", "W#16#", "DW#16#", "S5T#", "T#", "D#", "TOD#"]
        .iter()
        .any(|prefix| rhs.starts_with(prefix))
    {
        rhs.split(|ch: char| ch.is_ascii_digit())
            .next()
            .unwrap_or("")
            .to_string()
    } else if rhs.starts_with('"') {
        "STRING".to_string()
    } else if rhs.contains('.') || rhs.contains('E') {
        "REAL".to_string()
    } else if rhs.parse::<i64>().is_ok() {
        "INTEGER".to_string()
    } else {
        "OTHER".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROTECTED: &str = "FUNCTION FC 9 : INT\nTITLE =\nKNOW_HOW_PROTECT\nVERSION : 1.0\n\n\nVAR_INPUT\n  s : STRING [4];\nEND_VAR\nBEGIN\nEND_FUNCTION\n";
    const OPEN: &str = "FUNCTION FC 9 : INT\nTITLE =\nVERSION : 1.0\n\nBEGIN\nEND_FUNCTION\n";
    /// A name in the code is no header attribute.
    const NAMED: &str = "FUNCTION FC 9 : INT\nTITLE =\nVERSION : 1.0\n\nBEGIN\nNETWORK\nKNOW_HOW_PROTECT\nEND_FUNCTION\n";

    /// Generated source of a know-how protected block: header and
    /// interface, no code (STEP 7's library functions, e.g. LEN).
    #[test]
    fn a_protected_oracle_without_code_is_not_a_difference() {
        let interface = Interface::default();
        let code = vec!["SET".to_owned()];
        let rows: [(&str, &[String], Option<usize>, Status); 4] = [
            (PROTECTED, &[], Some(0), Status::Protected),
            (PROTECTED, &[], None, Status::Equal),
            (OPEN, &[], Some(0), Status::Different),
            (NAMED, &[], Some(0), Status::Different),
        ];
        for (reference, left, difference, expected) in rows {
            let verdict = classify(&Sides {
                is_db: false,
                reference: Some(reference),
                interface: &interface,
                left,
                right: &code,
                difference,
            });
            assert!(verdict.status == expected, "{}", expected.name());
        }
    }
}
