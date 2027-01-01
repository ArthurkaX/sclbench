//! Quoting rules for S7-1500 / TIA Portal identifiers.

pub(crate) const RESERVED_KEYWORDS: &[&str] = &[
    "NAME",
    "TIME",
    "DATE",
    "TOD",
    "DT",
    "S5TIME",
    "DTL",
    "BOOL",
    "BYTE",
    "WORD",
    "DWORD",
    "LWORD",
    "SINT",
    "INT",
    "DINT",
    "LINT",
    "USINT",
    "UINT",
    "UDINT",
    "ULINT",
    "REAL",
    "LREAL",
    "CHAR",
    "WCHAR",
    "STRING",
    "WSTRING",
    "ARRAY",
    "STRUCT",
    "END_STRUCT",
    "VAR",
    "END_VAR",
    "TYPE",
    "END_TYPE",
    "IF",
    "THEN",
    "ELSE",
    "ELSIF",
    "END_IF",
    "CASE",
    "OF",
    "END_CASE",
    "FOR",
    "TO",
    "BY",
    "DO",
    "END_FOR",
    "WHILE",
    "END_WHILE",
    "REPEAT",
    "UNTIL",
    "END_REPEAT",
    "RETURN",
    "TRUE",
    "FALSE",
    "AND",
    "OR",
    "XOR",
    "NOT",
    "MOD",
    "AT",
];

pub fn is_simple_ident(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    // IEC 61131-3 / TIA Portal forbids consecutive or trailing underscores in unquoted identifiers.
    if name.contains("__") || name.ends_with('_') {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn is_block_or_addr_name(upper: &str) -> bool {
    const BLOCK_PREFIXES: &[&str] = &["SFB", "SFC", "UDT", "SDT", "OB", "FB", "FC", "DB"];
    for prefix in BLOCK_PREFIXES {
        if let Some(rest) = upper.strip_prefix(prefix)
            && rest.bytes().all(|b| b.is_ascii_digit())
        {
            return true;
        }
    }
    const ADDR_PREFIXES: &[&str] = &[
        "PIB", "PIW", "PID", "PQB", "PQW", "PQD", "DBB", "DBW", "DBD", "DBX", "PI", "PQ", "IB",
        "IW", "ID", "QB", "QW", "QD", "MB", "MW", "MD", "LB", "LW", "LD", "I", "Q", "M", "L", "T",
        "C",
    ];
    for prefix in ADDR_PREFIXES {
        if let Some(rest) = upper.strip_prefix(prefix)
            && !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_digit())
        {
            return true;
        }
    }
    false
}

/// Quotes a name the way TIA source text does when it is not a plain identifier.
pub fn quote_if_needed(name: &str) -> String {
    if name.is_empty() || name.starts_with(['"', '#', '%']) {
        return name.to_owned();
    }
    let upper = name.to_ascii_uppercase();
    if !is_simple_ident(name)
        || RESERVED_KEYWORDS.contains(&upper.as_str())
        || is_block_or_addr_name(&upper)
    {
        format!("\"{name}\"")
    } else {
        name.to_owned()
    }
}
