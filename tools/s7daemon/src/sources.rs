//! STEP 7 source files (SCL and STL/AWL) in a program's Sources folder: types (`.scl`/`.awl`),
//! file names, and extracting which blocks a source defines (`FUNCTION_BLOCK FB10` or `"symbol"`).

use crate::blocks::parse_block;
use std::collections::BTreeMap;

/// The source types s7daemon syncs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceKind {
    Scl,
    Awl,
}

/// STEP 7 `S7SourceType` COM constants (`S7ABATCX.TLB`).
pub const CONCRETE_AWL: i32 = 1_122_309;
pub const CONCRETE_SCL: i32 = 1_122_310;

impl SourceKind {
    pub fn extension(self) -> &'static str {
        match self {
            SourceKind::Scl => "scl",
            SourceKind::Awl => "awl",
        }
    }

    pub fn from_extension(ext: &str) -> Option<SourceKind> {
        let ext = ext.trim().trim_start_matches('.');
        if ext.eq_ignore_ascii_case("scl") {
            Some(SourceKind::Scl)
        } else if ext.eq_ignore_ascii_case("awl") {
            Some(SourceKind::Awl)
        } else {
            None
        }
    }

    pub fn from_concrete_type(ct: i32) -> Option<SourceKind> {
        match ct {
            CONCRETE_AWL => Some(SourceKind::Awl),
            CONCRETE_SCL => Some(SourceKind::Scl),
            _ => None,
        }
    }

    /// Best-effort type from source text when neither `ConcreteType` nor extension gave it.
    pub fn infer_from_text(text: &str) -> SourceKind {
        let upper = text.to_ascii_uppercase();
        if text.contains(":=")
            || upper.contains("{SCL_")
            || upper.contains("END_IF")
            || upper.contains("END_FOR")
            || upper.contains("END_CASE")
            || upper.contains("END_WHILE")
        {
            SourceKind::Scl
        } else {
            SourceKind::Awl
        }
    }
}

/// Keeps a STEP 7 source name safe for a file name without losing its identity.
pub fn source_file_name(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return None;
    }
    let out: String = trimmed
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let out = out.trim();
    (!out.is_empty()).then(|| out.to_string())
}

/// A block declaration found in an `.scl` or `.awl` source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockDecl {
    /// Explicit block number, e.g. `FB10`, `OB1`, `DB163`, `UDT3`.
    Block(String),
    /// Symbolic block name in quotes, e.g. `FUNCTION_BLOCK "Motor"`.
    Symbol { kind: &'static str, symbol: String },
}

/// Strips `(* ... *)` block comments and `// ...` line comments while preserving string literals
/// (`'...'` and `"..."`); ops::partial reads the same text again for its callers of an
/// interface change.
pub(crate) fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\'' | b'"' => {
                let q = b[i];
                let start = i;
                i += 1;
                while i < b.len() {
                    if b[i] == b'$' && q == b'\'' && i + 1 < b.len() {
                        i += 2;
                        continue;
                    }
                    if b[i] == q {
                        i += 1;
                        break;
                    }
                    if b[i] == b'\n' {
                        break;
                    }
                    i += 1;
                }
                out.push_str(&text[start..i]);
            }
            b'(' if i + 1 < b.len() && b[i + 1] == b'*' => {
                i += 2;
                while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b')') {
                    if b[i] == b'\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
                i = (i + 2).min(b.len());
                out.push(' ');
            }
            b'/' if i + 1 < b.len() && b[i + 1] == b'/' => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            _ => {
                let ch = text[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    out
}

const DECL_KEYWORDS: [(&str, &str); 5] = [
    ("ORGANIZATION_BLOCK", "OB"),
    ("FUNCTION_BLOCK", "FB"),
    ("FUNCTION", "FC"),
    ("DATA_BLOCK", "DB"),
    ("TYPE", "UDT"),
];

/// Blocks declared in an SCL or STL source text (`ORGANIZATION_BLOCK OB1`, `FUNCTION_BLOCK "Motor"`,
/// `TYPE UDT 1`, etc.).
pub fn defined_blocks(text: &str) -> Vec<BlockDecl> {
    let clean = strip_comments(text);
    let mut out = Vec::new();
    for line in clean.lines() {
        let trimmed = line.trim_start();
        let Some((kw, kind)) = DECL_KEYWORDS.iter().find(|(kw, _)| {
            trimmed
                .get(..kw.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(kw))
                && trimmed
                    .as_bytes()
                    .get(kw.len())
                    .is_some_and(u8::is_ascii_whitespace)
        }) else {
            continue;
        };
        let rest = trimmed[kw.len()..].trim_start();
        if let Some(after_q) = rest.strip_prefix('"') {
            if let Some(end_q) = after_q.find('"') {
                let sym = after_q[..end_q].trim();
                if !sym.is_empty() {
                    out.push(BlockDecl::Symbol {
                        kind,
                        symbol: sym.to_string(),
                    });
                }
            }
            continue;
        }
        // e.g. `FB10`, `FB 10`, `FC65 : VOID`, `UDT 1`, `DB163 FB65`
        let head = take_word(rest);
        let candidate = if head.eq_ignore_ascii_case(kind) {
            let after_kind = rest[head.len()..].trim_start();
            let digits = take_digits(after_kind);
            format!("{kind}{digits}")
        } else {
            head.to_string()
        };
        if let Some(block) = parse_block(&candidate)
            && block.starts_with(kind)
        {
            out.push(BlockDecl::Block(block));
        }
    }
    out
}

fn take_word(s: &str) -> &str {
    let end = s
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(s.len());
    &s[..end]
}

fn take_digits(s: &str) -> &str {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    &s[..end]
}

/// Resolves declarations in `text` to concrete block names (`FB10`, `OB1`, …) using a lowercase
/// symbol → block map (from the symbol table or block list).
pub fn resolve_defined_blocks(
    text: &str,
    symbol_to_block: &BTreeMap<String, String>,
) -> Vec<String> {
    let mut out = Vec::new();
    for decl in defined_blocks(text) {
        let block = match decl {
            BlockDecl::Block(b) => Some(b),
            BlockDecl::Symbol { kind, symbol } => symbol_to_block
                .get(&symbol.to_ascii_lowercase())
                .filter(|b| b.starts_with(kind))
                .cloned(),
        };
        if let Some(b) = block
            && !out.contains(&b)
        {
            out.push(b);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_names() {
        assert_eq!(
            SourceKind::from_concrete_type(CONCRETE_SCL),
            Some(SourceKind::Scl)
        );
        assert_eq!(
            SourceKind::from_concrete_type(CONCRETE_AWL),
            Some(SourceKind::Awl)
        );
        assert_eq!(SourceKind::from_concrete_type(1122311), None);
        assert_eq!(SourceKind::from_extension(".SCL"), Some(SourceKind::Scl));
        assert_eq!(SourceKind::from_extension("awl"), Some(SourceKind::Awl));
        assert_eq!(SourceKind::from_extension("txt"), None);
        assert_eq!(
            SourceKind::infer_from_text("{Scl_CreateDebugInfo:='n'}\nFUNCTION FC1 : VOID"),
            SourceKind::Scl
        );
        assert_eq!(
            SourceKind::infer_from_text("FUNCTION FC 1 : VOID\nBEGIN\nNETWORK\n"),
            SourceKind::Awl
        );
        assert_eq!(
            source_file_name("10_02_udt_devices"),
            Some("10_02_udt_devices".into())
        );
        assert_eq!(source_file_name("My Source"), Some("My Source".into()));
        assert_eq!(source_file_name("a/b:c"), Some("a_b_c".into()));
        assert_eq!(source_file_name(".."), None);
    }

    #[test]
    fn parses_scl_and_stl_declarations() {
        let src = "\
{Scl_CreateDebugInfo:='n'}
// FUNCTION FC99 : VOID
(*
FUNCTION_BLOCK FB99
*)
TYPE UDT 1
END_TYPE
TYPE \"MyUdt\"
END_TYPE
FUNCTION FC65 : VOID
  VAR_TEMP x : INT; END_VAR
BEGIN
  x := 1; // comment with (*
END_FUNCTION
FUNCTION_BLOCK FB10
END_FUNCTION_BLOCK
FUNCTION_BLOCK \"Motor\"
END_FUNCTION_BLOCK
DATA_BLOCK DB163 FB65
BEGIN
END_DATA_BLOCK
ORGANIZATION_BLOCK OB1
END_ORGANIZATION_BLOCK
";
        assert_eq!(
            defined_blocks(src),
            vec![
                BlockDecl::Block("UDT1".into()),
                BlockDecl::Symbol {
                    kind: "UDT",
                    symbol: "MyUdt".into()
                },
                BlockDecl::Block("FC65".into()),
                BlockDecl::Block("FB10".into()),
                BlockDecl::Symbol {
                    kind: "FB",
                    symbol: "Motor".into()
                },
                BlockDecl::Block("DB163".into()),
                BlockDecl::Block("OB1".into()),
            ]
        );
        let syms = BTreeMap::from([
            ("motor".into(), "FB20".into()),
            ("myudt".into(), "UDT5".into()),
            ("wrong".into(), "FC1".into()),
        ]);
        assert_eq!(
            resolve_defined_blocks(src, &syms),
            vec!["UDT1", "UDT5", "FC65", "FB10", "FB20", "DB163", "OB1"]
        );
    }

    #[test]
    fn parses_testproj_mega_sources_if_present() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let candidates = [
            std::env::var_os("S7DAEMON_MEGA_SRC").map(std::path::PathBuf::from),
            Some(root.join("../../testproj/mega/src")),
        ];
        let Some(dir) = candidates.into_iter().flatten().find(|p| p.is_dir()) else {
            return;
        };
        let mut count = 0;
        let mut total_blocks = 0;
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let p = entry.path();
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            if SourceKind::from_extension(ext).is_none() {
                continue;
            }
            let bytes = std::fs::read(&p).unwrap();
            let text = crate::blocks::decode(&bytes);
            let blocks = defined_blocks(&text);
            assert!(
                !blocks.is_empty(),
                "{}: expected defined blocks",
                p.display()
            );
            count += 1;
            total_blocks += blocks.len();
        }
        assert!(
            count >= 70 && total_blocks >= 400,
            "count={count} total_blocks={total_blocks}"
        );
    }

    #[test]
    fn defined_blocks_handles_multibyte_chars_across_keyword_lengths() {
        // Multibyte characters (escaped so the repo stays ASCII) positioned across
        // each keyword length (4=TYPE, 8=FUNCTION, 10=DATA_BLOCK, 14=FUNCTION_BLOCK,
        // 18=ORGANIZATION_BLOCK) must never panic, and a following declaration is found.
        for line in [
            "aaa\u{043C} rest",
            "aaaaaaa\u{043C} rest",
            "aaaaaaaaa\u{043C} rest",
            "aaaaaaaaaaaaa\u{043C} rest",
            "aaaaaaaaaaaaaaaaa\u{043C} rest",
            "aaa\u{00E4} rest",
            "aaaaaaaaaaaaaaaaa\u{00FC} rest",
        ] {
            let src = format!("{line}\nFUNCTION FC 7 : VOID\nBEGIN\nEND_FUNCTION\n");
            let got = defined_blocks(&src);
            assert_eq!(got, [BlockDecl::Block("FC7".to_string())], "{line:?}");
        }
    }
}
