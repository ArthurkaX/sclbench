//! The properties of blocks and sources read through COM (`meta`), as the snapshot the project's
//! files give: the fallback when `s7p` cannot read them, for the one-shot helper's `META` index and
//! `s7com32.exe`'s `meta` alike.

use crate::blocks::parse_block;
use crate::desktop::selection::ProgramRef;
use crate::s7p_read::{BlockSnap, ProgramSnap, ProjectSnap, SourceSnap};
use crate::sources::SourceKind;
use std::collections::BTreeMap;

/// A program of a metadata read, its blocks and sources added by [`meta_block`]/[`meta_source`].
pub fn meta_program(program: ProgramRef) -> ProgramSnap {
    ProgramSnap {
        folder: None,
        program,
        blocks: BTreeMap::new(),
        sources: BTreeMap::new(),
        symbol_to_block: BTreeMap::new(),
        // the metadata run reads no table: the read helper exports it (`Y:`)
        symbols: Err("read through COM metadata".into()),
    }
}

/// A block's COM properties (`Modified` as the OLE date's hex bits) into its program's snapshot;
/// a name that is no block is left out.
pub fn meta_block(
    p: &mut ProgramSnap,
    name: &str,
    symbol: &str,
    lang: &str,
    size: &str,
    modified: &str,
) {
    let Some(bname) = parse_block(name) else {
        return;
    };
    let sym = (!symbol.is_empty()).then(|| symbol.to_string());
    let is_scl = (bname.starts_with("OB") || bname.starts_with("FB") || bname.starts_with("FC"))
        && lang.eq_ignore_ascii_case("SCL");
    let stamp = format!("com:{modified}:{size}:{lang}:{symbol}");
    let compile_sig = format!("com:{modified}:{size}");
    let timestamp_ms = ole_date_bits_to_1984_ms(modified);
    if let Some(s) = &sym {
        p.symbol_to_block
            .insert(s.to_ascii_lowercase(), bname.clone());
    }
    p.blocks.insert(
        bname.clone(),
        BlockSnap {
            source_flags: Vec::new(),
            name: bname,
            symbol: sym,
            is_scl,
            stamp,
            compile_sig,
            timestamp_ms,
            content: None,
        },
    );
}

/// A source's COM properties into its program's snapshot; a source of no kind s7daemon keeps
/// is left out.
pub fn meta_source(
    p: &mut ProgramSnap,
    name: &str,
    ext: &str,
    ctype: i32,
    size: &str,
    modified: &str,
) {
    let Some(kind) =
        SourceKind::from_concrete_type(ctype).or_else(|| SourceKind::from_extension(ext))
    else {
        return;
    };
    let stamp = format!("com:{modified}:{size}:{ctype}:{}", kind.extension());
    let timestamp_ms = ole_date_bits_to_1984_ms(modified);
    p.sources.insert(
        name.to_string(),
        SourceSnap {
            name: name.to_string(),
            kind,
            stamp,
            defined_blocks: Vec::new(),
            text: None,
            timestamp_ms,
        },
    );
}

/// `index.tsv` of a `META` batch run (COM metadata fallback when `s7p` cannot read the project).
pub fn parse_meta_index(text: &str) -> Result<ProjectSnap, String> {
    let mut programs: Vec<ProgramSnap> = Vec::new();
    for line in text
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.is_empty())
    {
        let f: Vec<&str> = line.split('\t').collect();
        let program = |programs: &mut Vec<ProgramSnap>| -> Result<usize, String> {
            let idx: usize = f[1]
                .parse()
                .map_err(|_| format!("meta index.tsv: {line:?}"))?;
            if idx >= programs.len() {
                return Err(format!("meta index.tsv: unknown program: {line:?}"));
            }
            Ok(idx)
        };
        match f.first().copied() {
            Some("P") if f.len() >= 4 => programs.push(meta_program(ProgramRef {
                name: f[2].into(),
                parent: f[3].into(),
            })),
            Some("BM") if f.len() >= 7 => {
                let i = program(&mut programs)?;
                meta_block(&mut programs[i], f[2], f[3], f[4], f[5], f[6]);
            }
            Some("SM") if f.len() >= 7 => {
                let i = program(&mut programs)?;
                let ctype: i32 = f[4].parse().unwrap_or(-1);
                meta_source(&mut programs[i], f[2], f[3], ctype, f[5], f[6]);
            }
            _ => return Err(format!("meta index.tsv: {line:?}")),
        }
    }
    Ok(ProjectSnap {
        programs,
        via: "com-meta",
    })
}

fn ole_date_bits_to_1984_ms(hex: &str) -> Option<i64> {
    let bits = u64::from_str_radix(hex.trim(), 16).ok()?;
    let days = f64::from_bits(bits);
    if !days.is_finite() || days <= 0.0 {
        return None;
    }
    Some(((days - 30_682.0) * 86_400_000.0).round() as i64)
}
