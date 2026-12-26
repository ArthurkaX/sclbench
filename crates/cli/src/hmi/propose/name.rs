//! Whether a panel tag's name is meaningful enough to propose: not an
//! address in disguise and not a default name, with one table of cases.

/// Whether a tag name is meaningful enough to propose: not an address in
/// disguise (`DB20_DBW150`, `DBW_010`, `DW_548`, `M_035_7`,
/// `DB38_DBB140_169`, with any separators and leading zeros) and not a
/// default name (`Tag_12`, `Variable_3`). When in doubt it is not
/// meaningful.
pub(super) fn meaningful(name: &str) -> bool {
    let trimmed = name.trim();
    if !trimmed.chars().any(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    let upper = trimmed.to_ascii_uppercase();
    let compact: String = upper
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    for prefix in ["TAG", "VARIABLE"] {
        if let Some(rest) = compact.strip_prefix(prefix)
            && (rest.is_empty() || rest.chars().all(|c| c.is_ascii_digit()))
        {
            return false;
        }
    }
    !address_disguise(&upper)
}

const ADDRESS_PREFIXES: &[&str] = &[
    "A", "AB", "AD", "AW", "C", "DB", "DBB", "DBD", "DBW", "DBX", "DI", "DIB", "DID", "DIW", "DIX",
    "DW", "E", "EB", "ED", "EW", "FB", "FC", "I", "IB", "ID", "IW", "L", "LB", "LD", "LW", "M",
    "MB", "MD", "MW", "OB", "PAB", "PAD", "PAW", "PEB", "PED", "PEW", "PIB", "PID", "PIW", "PQB",
    "PQD", "PQW", "Q", "QB", "QD", "QW", "SFB", "SFC", "T", "UDT", "VAT", "Z",
];

/// Whether a name is an S7 address in disguise: `DB20_DBW150`,
/// `DBW_010`, `DW_548`, `M_035_7`, `DB38_DBB140_169`, and a short word
/// glued before one (`D.DBW_040`), with any separators and leading zeros.
/// Runs of letters and digits are kept apart at separators too, so a name
/// ending in letters that happen to spell a prefix (`PT_LED-Abbild 1`)
/// is not an address.
fn address_disguise(name: &str) -> bool {
    let mut runs: Vec<(bool, String)> = Vec::new();
    for token in name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
    {
        for c in token.chars() {
            let digit = c.is_ascii_digit();
            match runs.last_mut() {
                Some((last, text)) if *last == digit => text.push(c),
                _ => runs.push((digit, c.to_string())),
            }
        }
        // a separator starts a new run even if the next token has the same
        // kind, so `D.DBW` keeps its word apart from the address prefix
        runs.push((false, String::new()));
    }
    runs.retain(|(_, text)| !text.is_empty());
    for start in 0..runs.len() {
        if runs[..start].iter().any(|(digit, _)| *digit) {
            continue;
        }
        let Some((false, first)) = runs.get(start) else {
            continue;
        };
        if ADDRESS_PREFIXES.contains(&first.as_str()) && address_runs(first, &runs[start..]) {
            return true;
        }
    }
    false
}

fn address_runs(first: &str, runs: &[(bool, String)]) -> bool {
    let mut i = 1;
    if runs.get(i).is_none_or(|(digit, _)| !digit) {
        return false;
    }
    i += 1;
    while runs.get(i).is_some_and(|(digit, _)| *digit) {
        i += 1;
    }
    if first == "DB" && runs.get(i).is_some_and(|(digit, _)| !digit) {
        let Some((_, prefix)) = runs.get(i) else {
            return false;
        };
        if !ADDRESS_PREFIXES.contains(&prefix.as_str())
            || runs.get(i + 1).is_none_or(|(digit, _)| !digit)
        {
            return false;
        }
        i += 2;
        while runs.get(i).is_some_and(|(digit, _)| *digit) {
            i += 1;
        }
    }
    i == runs.len()
}

#[cfg(test)]
mod tests {
    use super::meaningful;

    #[test]
    fn meaningful_names_are_table_cases() {
        let cases = [
            ("DB20_DBW150", false),
            ("D.DBW_040", false),
            ("D_DBW040", false),
            ("PT_LED-Abbild  1", true),
            ("DB20.DBW150", false),
            ("DB 20 DBW 150", false),
            ("db020-dbw0150", false),
            ("DBW_010", false),
            ("DBW010", false),
            ("DW_548", false),
            ("DW548", false),
            ("M_035_7", false),
            ("M 35.7", false),
            ("M0357", false),
            ("DB38_DBB140_169", false),
            ("DB38.DBB140.169", false),
            ("Tag_12", false),
            ("Tag-0012", false),
            ("Tag12", false),
            ("Tag", false),
            ("Variable_3", false),
            ("VARIABLE_0003", false),
            ("Variable3", false),
            ("Motor", true),
            ("Motor1", true),
            ("Motor_2", true),
            ("Motor-Speed", true),
            ("M10x", true),
            ("DB20_Pump", true),
            ("TagMotor", true),
            ("VariableSpeed", true),
            ("Pump_Start", true),
            ("S7_200", true),
            ("Speed", true),
        ];
        for (name, expected) in cases {
            assert_eq!(meaningful(name), expected, "{name}");
        }
    }
}
