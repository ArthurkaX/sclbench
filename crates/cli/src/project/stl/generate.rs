//! The restricted GenerateSource writer used by s7daemon. A refusal has no
//! output file. Keep the display listing and import source writers independent.
use super::{InstanceNames, db_source, declaration_texts};
use crate::{
    exit::Failure,
    project::{db_names::source_names, display_version, interfaces::udt_declaration_texts},
    text::{ansi, stored_text},
};
use sclbench_mc7::{DataType, DbOrigin, DeclaredName, UdtLayout, UdtTexts, db_origin};
use sclbench_s7p::{Block, BlockType, InstanceAccess, Language, Subblock, SubblockKind};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

type Checked<T> = Result<T, &'static str>;

pub fn run(project: &Path, list: &Path, out: &Path) -> Result<(), Failure> {
    let io = |e: std::io::Error| Failure::input(e.to_string());
    let mut requests = BTreeMap::<String, BTreeSet<String>>::new();
    for line in fs::read_to_string(list).map_err(io)?.lines() {
        let fields: Vec<_> = line.split_ascii_whitespace().collect();
        let [folder, name] = fields.as_slice() else {
            return Err(Failure::input("expected FOLDER BLOCK"));
        };
        let folder = sclbench_s7p::normalize_folder_id(folder);
        if folder.len() != 8
            || !folder.bytes().all(|c| c.is_ascii_hexdigit())
            || !name.bytes().all(|c| c.is_ascii_alphanumeric())
        {
            return Err(Failure::input("invalid folder or block name"));
        }
        requests
            .entry(folder)
            .or_default()
            .insert(name.to_ascii_uppercase());
    }
    let p = crate::project::open(project)?;
    fs::create_dir_all(out).map_err(io)?;
    if fs::read_dir(out).map_err(io)?.next().is_some() {
        return Err(Failure::input("source output directory must be empty"));
    }
    for (folder, names) in requests {
        let dir = out.join(&folder);
        fs::create_dir(&dir).map_err(io)?;
        let blocks = p
            .blocks(Some(&folder))
            .map_err(|e| Failure::input(e.to_string()))?;
        let program = Program::new(&blocks);
        let mut index = BTreeMap::new();
        for b in &blocks {
            index
                .entry(format!("{}{}", b.kind, b.number))
                .and_modify(|item| *item = None)
                .or_insert(Some(b));
        }
        for name in names {
            let result = match index.get(&name) {
                Some(Some(b)) => program.render(b),
                _ => Err("block missing or ambiguous"),
            };
            match result {
                Ok(bytes) => {
                    fs::write(dir.join(format!("{name}.awl")), &bytes).map_err(io)?;
                    outln!("{folder}\t{name}\t{}", bytes.len())?;
                }
                Err(reason) => outln!("{folder}\t{name}\t{reason}")?,
            }
        }
    }
    Ok(())
}

struct Program {
    udts: BTreeMap<u16, String>,
    texts: BTreeMap<String, String>,
    instances: InstanceNames,
    fb_stamps: BTreeMap<u16, Vec<u8>>,
}

impl Program {
    fn new(blocks: &[Block]) -> Self {
        let udts = udt_declaration_texts(blocks);
        Self {
            texts: declaration_texts(blocks, &udts),
            udts,
            instances: InstanceNames::with_stamps(blocks),
            fb_stamps: blocks
                .iter()
                .filter(|b| b.kind == BlockType::Fb)
                .filter_map(|b| {
                    let code = b
                        .subblocks
                        .iter()
                        .find(|s| SubblockKind::code_of(b.kind) == Some(s.kind))?;
                    Some((u16::try_from(b.number).ok()?, code.timestamp2.clone()))
                })
                .collect(),
        }
    }

    fn render(&self, b: &Block) -> Checked<Vec<u8>> {
        if !matches!(b.kind, BlockType::Db | BlockType::Udt) {
            return Err("code stays on STEP 7");
        }
        if !b.problems.is_empty() {
            return Err("damaged block record");
        }
        let mut seen = BTreeSet::new();
        for s in &b.subblocks {
            if !seen.insert(s.kind.code()) {
                return Err("duplicate subblock");
            }
            if s.attributes & 0x40 != 0 && crate::project::core::blocks::siemens_author(b) {
                return Err("KNOW_HOW_PROTECT");
            }
            // Only record/flag combinations observed in the generated data sources.
            let known = match (b.kind, s.kind, s.attributes) {
                (BlockType::Db, SubblockKind::DbData, 5) => {
                    matches!(db_origin(&s.interface), Some(DbOrigin::Sfb(_)))
                }
                (BlockType::Db, SubblockKind::DbData | SubblockKind::Other(66), 1)
                | (BlockType::Db, SubblockKind::DbText | SubblockKind::Other(20), 0)
                | (BlockType::Udt, SubblockKind::UdtText | SubblockKind::Other(39), 0 | 1)
                | (BlockType::Udt, SubblockKind::Other(69), 1) => true,
                _ => false,
            };
            if !known || s.instance_access != Some(InstanceAccess::Ar2Relative) {
                return Err("standard or unsupported attributes");
            }
        }
        let lines = match b.kind {
            BlockType::Udt => self.udt(b)?,
            BlockType::Db => self.db(b)?,
            _ => unreachable!(),
        };
        let text = lines.join("\r\n") + "\r\n\r\n";
        let (bytes, lost) = ansi(&text);
        // A euro sign is 0x88 in cp1251, which a CHAR shows, and 0x80 in
        // cp1252: which byte the record holds is lost here.
        if lost != 0 || bytes.contains(&0) || text.contains('\u{20ac}') {
            return Err("unrepresentable source text");
        }
        Ok(bytes)
    }

    fn udt(&self, b: &Block) -> Checked<Vec<String>> {
        let s = part(b, SubblockKind::UdtText).ok_or("missing UDT declaration")?;
        if s.language != Language::Stl || display_version(&s.version) == "0.0" {
            return Err("unsupported UDT language or uncertain VERSION");
        }
        let number = u16::try_from(b.number).map_err(|_| "invalid UDT number")?;
        let layout = UdtLayout::of(
            number,
            &UdtTexts {
                texts: &self.udts,
                symbol: &|_| None,
            },
        )
        .ok_or("unresolved UDT layout")?;
        if layout.names.is_empty() {
            return Err("empty UDT layout");
        }
        let mut out = vec![format!("TYPE UDT {}", b.number)];
        header(&mut out, s)?;
        structure(&mut out, &stored_text(&s.code))?;
        out.push("END_TYPE".into());
        Ok(out)
    }

    fn db(&self, b: &Block) -> Checked<Vec<String>> {
        let s = part(b, SubblockKind::DbData).ok_or("missing DB data")?;
        if s.language != Language::Db {
            return Err("unsupported DB language or attributes");
        }
        if s.local_data_length != 0 {
            return Err("READ_ONLY or unknown DB flags");
        }
        let [_, _, _, list_lo, list_hi, init_lo, init_hi, ..] = s.interface.as_slice() else {
            return Err("truncated declaration record");
        };
        let record_len = 7
            + usize::from(u16::from_le_bytes([*list_lo, *list_hi]))
            + usize::from(u16::from_le_bytes([*init_lo, *init_hi]));
        if record_len > s.interface.len() {
            return Err("truncated declaration or initial values");
        }
        let mut out = vec![format!("DATA_BLOCK DB {}", b.number)];
        if let Some(info) = part(b, SubblockKind::Other(20))
            && !info.interface.is_empty()
        {
            let info =
                sclbench_mc7::block_info(&info.interface).ok_or("invalid DB title or comment")?;
            if info.title.contains(['\r', '\n']) || info.comment.contains('\r') {
                return Err("line break in the DB title or comment");
            }
            out.extend(super::block_heading(&info).lines().map(str::to_owned));
        }
        header(&mut out, s)?;
        let origin = db_origin(&s.interface).ok_or("unknown DB origin")?;
        match origin {
            DbOrigin::Global => {
                let text = if let Some(decl) = part(b, SubblockKind::DbText) {
                    if decl.timestamp2 != s.timestamp2 {
                        return Err("stale DB declaration");
                    }
                    stored_text(&decl.code)
                } else {
                    sclbench_mc7::db_struct_with_initials(&s.interface)
                        .ok_or("unverified declaration or initial values")?
                };
                structure(&mut out, &text)?;
            }
            DbOrigin::Fb(n) => {
                // whether STEP 7 then shows the FB's names has no evidence
                if self.fb_stamps.get(&n).is_some_and(|t| *t != s.timestamp2) {
                    return Err("instance DB older or newer than its FB");
                }
                out.push(format!(" FB {n}"));
            }
            DbOrigin::Sfb(n) => out.push(format!(" SFB {n}")),
            DbOrigin::Udt(_) => return Err("UDT-based DB requires STEP 7"),
        }
        let mut contents =
            sclbench_mc7::db_contents_with(&s.interface, &s.code, self.instances.stamps.as_ref());
        let used = contents
            .members
            .iter()
            .map(|m| m.byte + m.size.max(1))
            .chain(contents.pointers.iter().map(|p| p.byte + 6))
            .max()
            .unwrap_or(0);
        if contents.values.is_empty()
            || used.next_multiple_of(2) != s.code.len()
            || contents.members.iter().any(|m| {
                matches!(m.ty, DataType::Other(_)) || (m.size == 0 && m.ty != DataType::Bool)
            })
        {
            return Err("empty or incomplete DB image");
        }
        // GenerateSource reads the current length even past the declared
        // capacity (DB2357). Refuse if the DB image itself ends too early.
        for m in contents.members.iter().filter(|m| m.ty == DataType::String) {
            if s.code
                .get(m.byte + 1)
                .is_none_or(|len| m.byte + usize::from(*len) + 2 > s.code.len())
            {
                return Err("truncated STRING value");
            }
        }
        // An upload without an FB declaration uses positional names. A
        // stored declaration must account for the entire decoded layout.
        let declaration = match origin {
            DbOrigin::Global => part(b, SubblockKind::DbText).map(|decl| stored_text(&decl.code)),
            DbOrigin::Fb(n) => self.texts.get(&format!("FB{n}")).cloned(),
            DbOrigin::Sfb(n) => self.texts.get(&format!("SFB{n}")).cloned(),
            DbOrigin::Udt(_) => unreachable!(),
        };
        if let Some(text) = declaration {
            let names = source_names(&text, &self.texts, contents.values.len());
            if names
                .iter()
                .zip(&contents.values)
                .any(|(name, v)| match name {
                    DeclaredName::Opaque(_) => true,
                    DeclaredName::Path { ty, .. } => *ty != Some(v.ty),
                })
                || !contents.name(names)
            {
                return Err("unresolved or inconsistent declaration shape");
            }
        }
        out.push("BEGIN".into());
        for v in contents.values {
            // STEP 7 omits the line for an unassigned ANY.
            if v.ty == DataType::Any && v.literal.is_none() && v.exact.is_none() {
                continue;
            }
            let literal = v.literal.ok_or("unknown DB value")?;
            let value = if v.ty == DataType::Real && literal == "NAN" {
                "nan"
            } else {
                &literal
            };
            out.push(format!("   {} := {value}; ", v.path));
        }
        if out.last().is_some_and(|line| line == "BEGIN") {
            return Err("no printable DB values");
        }
        out.push("END_DATA_BLOCK".into());
        Ok(out)
    }
}

fn part(b: &Block, kind: SubblockKind) -> Option<&Subblock> {
    b.subblocks.iter().find(|s| s.kind == kind)
}

fn header(out: &mut Vec<String>, s: &Subblock) -> Checked<()> {
    for (label, field) in [
        ("AUTHOR", &s.author),
        ("FAMILY", &s.family),
        ("NAME", &s.name),
    ] {
        let raw = stored_text(field);
        let value = raw.trim();
        if !value.is_empty() {
            let quoted = match value.to_ascii_uppercase().as_str() {
                "DI" | "UDT" => format!("'{value}'"),
                _ => db_source::header_value(value),
            };
            out.push(format!("{label} : {quoted}"));
        }
    }
    let ver = stored_text(&s.version);
    ver.trim().parse::<u8>().map_err(|_| "invalid VERSION")?;
    out.push(format!("VERSION : {}", display_version(&s.version)));
    out.push(String::new());
    Ok(())
}

fn structure(out: &mut Vec<String>, text: &str) -> Checked<()> {
    let mut lines = db_source::stored_lines(text);
    if lines.len() < 3
        || lines[0].trim() != "STRUCT"
        || lines.last().is_none_or(|l| l.trim() != "END_STRUCT ;")
    {
        return Err("missing or incomplete STRUCT");
    }
    lines.last_mut().unwrap().push('\t');
    out.push(String::new());
    out.extend(lines);
    Ok(())
}

#[cfg(test)]
mod tests;
