//! Blocks and their files: names (`FC5`), the view's file names (`fc5_Motor.awl`, as sclbench's
//! text view names them: `docs/DESIGN.md` "Text view", `rendered.rs` `block_stem`), and the text of
//! a source: STEP 7 writes and reads it in the ANSI code page (cp1252 here), the view keeps UTF-8.

/// The block types the sync folder carries: those STEP 7 generates an STL source for.
pub const SYNC_KINDS: [&str; 5] = ["OB", "FB", "FC", "DB", "UDT"];
/// Every block type, for telling block names in an editor's title.
const ALL_KINDS: [&str; 8] = ["OB", "FB", "FC", "DB", "UDT", "SFB", "SFC", "VAT"];

fn split(name: &str) -> Option<(String, u32)> {
    let digits = name.find(|c: char| c.is_ascii_digit())?;
    let (kind, number) = name.split_at(digits);
    if kind.is_empty()
        || !kind.bytes().all(|b| b.is_ascii_alphabetic())
        || !number.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    // "FC05" is not STEP 7's way of writing FC5
    if number.len() > 1 && number.starts_with('0') {
        return None;
    }
    Some((kind.to_ascii_uppercase(), number.parse().ok()?))
}

/// `fc5` → `FC5`, for the types the sync folder carries.
pub fn parse_block(name: &str) -> Option<String> {
    let (kind, n) = split(name.trim())?;
    SYNC_KINDS
        .contains(&kind.as_str())
        .then(|| format!("{kind}{n}"))
}

/// Any block name, `SFC20` and `VAT1` too.
pub fn parse_any_block(name: &str) -> Option<String> {
    let (kind, n) = split(name.trim())?;
    ALL_KINDS
        .contains(&kind.as_str())
        .then(|| format!("{kind}{n}"))
}

/// The order STEP 7 lists blocks in: by type, then number.
pub fn sort_key(block: &str) -> (usize, u32, String) {
    match split(block) {
        Some((kind, n)) => (
            ALL_KINDS.iter().position(|k| *k == kind).unwrap_or(99),
            n,
            String::new(),
        ),
        None => (100, 0, block.to_string()),
    }
}

/// `name` as a file name every file system takes: letters, digits, `-` and `_`, the rest `_`, at
/// most 40 characters; none when nothing is left (sclbench's `file_name`).
pub fn file_name(name: &str) -> Option<String> {
    let mut out = String::new();
    for c in name.trim().chars() {
        let c = if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
            c
        } else {
            '_'
        };
        if !(c == '_' && out.ends_with('_')) {
            out.push(c);
        }
    }
    let out: String = out.trim_matches('_').chars().take(40).collect();
    (!out.is_empty()).then_some(out)
}

/// `fc5_Motor`, `db15`: the block, then its symbol.
pub fn stem(block: &str, symbol: Option<&str>) -> String {
    let block = block.to_ascii_lowercase();
    match symbol.and_then(file_name) {
        Some(symbol) => format!("{block}_{symbol}"),
        None => block,
    }
}

/// The block a file's stem names: `fc5_Motor` → `FC5`.
pub fn block_of_stem(stem: &str) -> Option<String> {
    let head = stem.split_once('_').map_or(stem, |(h, _)| h);
    parse_block(head)
}

/// The header words (the lines between a block's first line and its declarations or code) that
/// STEP 7 does not compile back from the text it generated, each with the reason a write is refused.
const UNWRITABLE: [(&str, &str); 2] = [
    (
        "STANDARD",
        "a library block (STANDARD in its header): STEP 7 compiles no source with that keyword \
         (\"Keyword STANDARD not permitted\")",
    ),
    (
        "KNOW_HOW_PROTECT",
        "a know-how protected block: STEP 7's text of it has no code, so writing it would \
         replace the block's code with nothing",
    ),
];

/// Whether a source's block declares interface members or a non-VOID return type.
pub fn source_declares(text: &str) -> bool {
    let bytes = text.as_bytes();
    let split = sclbench_awl::split_source(bytes);
    let Some(unit) = split.units.first() else {
        return false;
    };
    let parsed = sclbench_awl::parse_declarations(unit, bytes);
    parsed
        .tree
        .sections
        .iter()
        .any(|section| !section.declarations.is_empty())
        || parsed.tree.return_type.as_deref().is_some_and(|ret| {
            let ret = String::from_utf8_lossy(ret);
            let ret = ret.trim();
            !ret.is_empty() && !ret.eq_ignore_ascii_case("VOID")
        })
}

/// Why the block text `text` (a file of `Blocks/`) must not be written into STEP 7, if it must not.
pub fn unwritable(text: &str) -> Option<&'static str> {
    let header: Vec<&str> = text
        .lines()
        .map(str::trim)
        .skip(1)
        .take_while(|line| {
            let word = line.split([' ', ':', '=', '\t']).next().unwrap_or_default();
            !(word.starts_with("VAR") || matches!(word, "BEGIN" | "STRUCT" | "NETWORK"))
        })
        .collect();
    // in the table's order: a library block is know-how protected too, and STANDARD is what
    // its compile fails on
    UNWRITABLE
        .iter()
        .find(|(word, _)| header.contains(word))
        .map(|(_, why)| *why)
}

/// Bytes STEP 7 wrote: UTF-8 when they are (with or without BOM), else cp1252.
pub fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => decode_cp1252(bytes),
    }
}

/// Bytes in cp1252, whether or not they are also UTF-8: what a STEP 7 table field holds.
pub fn decode_cp1252(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| cp1252_char(b)).collect()
}

const CP1252_80: [u16; 32] = [
    0x20AC, 0x0081, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0x008D, 0x017D, 0x008F, 0x0090, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x009D, 0x017E, 0x0178,
];

fn cp1252_char(b: u8) -> char {
    match b {
        0x80..=0x9F => char::from_u32(u32::from(CP1252_80[usize::from(b - 0x80)])).unwrap_or('?'),
        _ => char::from(b),
    }
}

/// The text in cp1252 for STEP 7, or the first character it cannot carry.
pub fn encode_cp1252(text: &str) -> Result<Vec<u8>, char> {
    text.chars()
        .map(|c| match u32::from(c) {
            n @ (0..=0x7F | 0xA0..=0xFF) => Ok(n as u8),
            n => CP1252_80
                .iter()
                .position(|&u| u32::from(u) == n)
                .map(|i| 0x80 + i as u8)
                .ok_or(c),
        })
        .collect()
}

/// A source's text as compared and as stored in git: LF line ends, no trailing blanks on a line, no
/// blank lines at the end, one final newline. What STEP 7 changes in these is no change.
pub fn normalize(text: &str) -> String {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out = String::with_capacity(text.len());
    for line in text.replace("\r\n", "\n").replace('\r', "\n").lines() {
        out.push_str(line.trim_end_matches([' ', '\t']));
        out.push('\n');
    }
    let kept = out.trim_end_matches('\n').len();
    out.truncate(kept);
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// The text with CRLF line ends, as the view's files and STEP 7's sources have them.
pub fn to_crlf(normalized: &str) -> String {
    normalized.replace('\n', "\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(parse_block("fc5"), Some("FC5".into()));
        assert_eq!(parse_block("UDT12"), Some("UDT12".into()));
        assert_eq!(parse_block("FC05"), None);
        assert_eq!(parse_block("SFC20"), None);
        assert_eq!(parse_any_block("SFC20"), Some("SFC20".into()));
        assert_eq!(parse_block("System Data"), None);
        assert_eq!(parse_block("CPU314"), None);
        assert_eq!(parse_block("FC"), None);
        assert_eq!(parse_block("5"), None);
        let mut v = vec!["FC10", "DB1", "OB1", "FC9", "UDT1", "FB2"];
        v.sort_by_key(|b| sort_key(b));
        assert_eq!(v, ["OB1", "FB2", "FC9", "FC10", "DB1", "UDT1"]);
    }

    #[test]
    fn stems() {
        assert_eq!(stem("FB6", Some("Prog")), "fb6_Prog");
        assert_eq!(stem("DB15", None), "db15");
        assert_eq!(stem("FC1", Some(" Motor  Ctl / 2 ")), "fc1_Motor_Ctl_2");
        assert_eq!(stem("FC1", Some("ÄÖ")), "fc1");
        assert_eq!(block_of_stem("fb6_Prog"), Some("FB6".into()));
        assert_eq!(block_of_stem("db15"), Some("DB15".into()));
        assert_eq!(block_of_stem("udt3_A_B"), Some("UDT3".into()));
        assert_eq!(block_of_stem("notes"), None);
        assert_eq!(block_of_stem("fc5x_y"), None);
    }

    /// Header words as STEP 7 generates them (VM, dlib): an IEC library function copied into a
    /// program (the first case, as generated) has both and fails on `STANDARD` ("Keyword STANDARD
    /// not permitted", line 7), as does a synthetic FC with `STANDARD` alone; a synthetic FC with
    /// `KNOW_HOW_PROTECT` and code compiled (60 bytes), its generated text had no code, and that
    /// text written back gave a block without it (38 bytes). The same words as a name or in the
    /// code do not count.
    #[test]
    fn unwritable_headers() {
        let cases: [(&str, bool); 6] = [
            (
                "FUNCTION \"AD_DT_TM\" : DATE_AND_TIME\nTITLE = Add DT Time\nKNOW_HOW_PROTECT\nAUTHOR : SIMATIC\nFAMILY : IEC\nNAME : AD_DT_TM\nSTANDARD\nVERSION : 1.2\n\n\nVAR_INPUT\n  T : DATE_AND_TIME ;\t//DT#yy-mm-dd-hh:mm:ss.sss\n  D : TIME ;\t//T#hh:mm:ss.sss\nEND_VAR\nBEGIN\nEND_FUNCTION\n",
                true,
            ),
            (
                "FUNCTION FC 9 : INT\nTITLE =\nKNOW_HOW_PROTECT\nVERSION : 1.0\n\n\nBEGIN\nEND_FUNCTION\n",
                true,
            ),
            (
                "FUNCTION FC 9 : VOID\nTITLE =\nSTANDARD\nBEGIN\nEND_FUNCTION\n",
                true,
            ),
            (
                "FUNCTION FC 9 : VOID\nTITLE =\nVERSION : 0.1\nBEGIN\nNETWORK\nTITLE =\n      NOP   0;\nEND_FUNCTION\n",
                false,
            ),
            (
                "FUNCTION FC 9 : VOID\nTITLE =\nVAR_TEMP\n  STANDARD : INT ;\nEND_VAR\nBEGIN\nKNOW_HOW_PROTECT\nEND_FUNCTION\n",
                false,
            ),
            (
                "DATA_BLOCK DB 3\nTITLE =\nVERSION : 0.1\nUNLINKED\nNON_RETAIN\n  STRUCT\n  a : INT ;\n  END_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n",
                false,
            ),
        ];
        for (text, refused) in cases {
            assert_eq!(unwritable(text).is_some(), refused, "{text}");
        }
        // the library block's reason is STANDARD, the word its compile fails on
        assert!(unwritable(cases[0].0).unwrap().contains("STANDARD"));
        assert!(unwritable(cases[1].0).unwrap().contains("know-how"));
    }

    #[test]
    fn cp1252_round_trip() {
        let text = "TITLE = Füllstand €5 – “ok”";
        let bytes = encode_cp1252(text).unwrap();
        assert_eq!(bytes[9], 0xFC);
        assert!(bytes.contains(&0x80) && bytes.contains(&0x96) && bytes.contains(&0x93));
        assert_eq!(decode(&bytes), text);
        assert_eq!(encode_cp1252("\u{416}"), Err('\u{416}'));
        assert_eq!(decode("ü".as_bytes()), "ü");
        assert_eq!(decode(b"\xEF\xBB\xBFx"), "x");
    }

    #[test]
    fn normalizing() {
        assert_eq!(normalize("a  \r\nb\t\r\n\r\n\r\n"), "a\nb\n");
        assert_eq!(normalize("\u{feff}a\rb"), "a\nb\n");
        assert_eq!(normalize(""), "");
        assert_eq!(normalize("\r\n\r\n"), "");
        assert_eq!(normalize("  x"), "  x\n");
        assert_eq!(to_crlf("a\nb\n"), "a\r\nb\r\n");
    }
}
