//! `sclbench addr`: the member of a DB at an absolute address
//! (`DB15.DBW 6`), as STL with absolute addresses leaves an agent to
//! work out by hand: its path under the names shown, its positional path
//! and type, the multi-instance it lies in, or why the address is not one
//! member (part of one, across several, padding, past the end).

use super::super::context::Ask;
use super::super::view::{Access, DbLayout, Location, Placed};
use crate::exit::Failure;
use sclbench_mc7::{DbAddress, DbOrigin, Width};
use std::path::Path;

#[derive(Debug, serde::Serialize)]
struct Addr {
    program: String,
    /// The address as STL spells it.
    address: String,
    db: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    symbol: Option<String>,
    /// `global`, `instance of FB10`, `instance of SFB4`.
    origin: String,
    /// The DB's length in bytes.
    size: usize,
    /// `whole`, `part_of`, `spans`, `padding` or `outside`.
    location: &'static str,
    /// What the STL listing comments the access with.
    comment: String,
    /// Bytes of the access that no member takes.
    padding: bool,
    /// The member hit, or the members the access touches.
    members: Vec<Member>,
    /// The innermost STRUCT or ARRAY holding the whole access, when the
    /// access is no one member.
    #[serde(skip_serializing_if = "Option::is_none")]
    within: Option<Member>,
}

#[derive(Debug, serde::Serialize)]
struct Member {
    #[serde(flatten)]
    placed: Placed,
    /// The DB path as STL names it: `"Sym".path` or `DB15.path`.
    full: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    instance: Option<Instance>,
}

/// The multi-instance a member lies in.
#[derive(Debug, serde::Serialize)]
struct Instance {
    /// The instance's path in the DB, shown and positional.
    shown: String,
    positional: String,
    /// `FB7`, `SFB4`.
    block: String,
    /// The member's path inside the instance: what the FB names it.
    member: String,
    member_positional: String,
}

pub fn run(path: &Path, words: &[String], ask: Ask<'_>) -> Result<(), Failure> {
    // every address is checked before any is answered
    let at = parse_all(words).map_err(Failure::input)?;
    let project = super::super::context::open(path, ask.proposed)?;
    let program = super::super::context::program(&project, ask.folder)?;
    let resolved = at
        .into_iter()
        .map(|at| resolve(program, at))
        .collect::<Result<Vec<_>, _>>()?;
    if ask.json {
        let text = json_array(&resolved).map_err(Failure::input)?;
        return outln!("{text}");
    }
    if ask.proposed {
        outln!("note\tthe proposals waiting are shown as if accepted")?;
    }
    for addr in &resolved {
        print(addr)?;
    }
    Ok(())
}

/// Parses every address on the command line, refusing an empty list.
fn parse_all(words: &[String]) -> Result<Vec<DbAddress>, String> {
    let parts = split_addresses(words);
    if parts.is_empty() {
        return Err("no address given".into());
    }
    parts.iter().map(|text| parse_address(text)).collect()
}

/// Serializes the resolved addresses as one JSON array, even for one address.
fn json_array(addrs: &[Addr]) -> Result<String, String> {
    serde_json::to_string(addrs).map_err(|e| e.to_string())
}

/// The addresses in the words of the command line: `DB15.DBW 6 DB15.DBX 2.3`
/// is two. An address starts where `DB`, a number and a dot do (the space
/// inside an address, `DB 15.DBD 8`, stays); commas between them are dropped.
fn split_addresses(words: &[String]) -> Vec<String> {
    let text = words.join(" ");
    let bytes = text.as_bytes();
    let starts_one = |at: usize| {
        let rest = &bytes[at..];
        let digits = rest
            .get(2..)
            .map(|r| {
                r.iter()
                    .skip_while(|c| **c == b' ')
                    .take_while(|c| c.is_ascii_digit())
                    .count()
            })
            .unwrap_or(0);
        rest.len() > 2 && rest[..2].eq_ignore_ascii_case(b"DB") && digits > 0 && {
            let after = rest[2..]
                .iter()
                .skip_while(|c| **c == b' ')
                .skip_while(|c| c.is_ascii_digit());
            after.clone().next() == Some(&b'.')
        }
    };
    let mut starts = (0..bytes.len())
        .filter(|at| text.is_char_boundary(*at) && starts_one(*at))
        .collect::<Vec<_>>();
    if starts.first() != Some(&0) {
        starts.insert(0, 0);
    }
    starts.push(text.len());
    starts
        .windows(2)
        .map(|w| {
            text[w[0]..w[1]]
                .trim_matches(|c: char| c.is_whitespace() || c == ',' || c == ';')
                .to_owned()
        })
        .filter(|part| !part.is_empty())
        .collect()
}

fn resolve(program: &super::super::view::ProgramView, at: DbAddress) -> Result<Addr, Failure> {
    let layout = program.db_layout(at.db).map_err(Failure::input)?;
    let access = Access {
        width: at.width,
        byte: usize::from(at.byte),
        bit: at.bit,
    };
    let location = layout.locate(access);
    Ok(Addr {
        program: program.id().to_owned(),
        address: spelled(at),
        db: at.db,
        symbol: layout.symbol.clone(),
        origin: origin_text(layout.origin),
        size: layout.size,
        comment: layout.comment_at(access),
        ..found(&layout, &location)
    })
}

/// What `location` says, the members with their instances.
fn found(layout: &DbLayout, location: &Location<'_>) -> Addr {
    let member = |placed: &Placed| member(layout, placed);
    let (kind, members, padding, within) = match location {
        Location::Whole(hit) => ("whole", vec![member(hit)], false, None),
        Location::PartOf(hit) => ("part_of", vec![member(hit)], false, None),
        Location::Spans {
            parts,
            padding,
            within,
        } => (
            "spans",
            parts.iter().map(|part| member(part)).collect(),
            *padding,
            within.map(member),
        ),
        Location::Padding { within } => ("padding", Vec::new(), true, within.map(member)),
        Location::Outside => ("outside", Vec::new(), false, None),
    };
    Addr {
        program: String::new(),
        address: String::new(),
        db: layout.db,
        symbol: None,
        origin: String::new(),
        size: 0,
        location: kind,
        comment: String::new(),
        padding,
        members,
        within,
    }
}

fn member(layout: &DbLayout, placed: &Placed) -> Member {
    Member {
        full: layout.display(&placed.shown),
        instance: layout.instance_of(placed).map(|found| Instance {
            shown: found.instance.shown.clone(),
            positional: found.instance.positional.clone(),
            block: format!("{}{}", found.block.kind, found.block.number),
            member: found.shown,
            member_positional: found.positional,
        }),
        placed: placed.clone(),
    }
}

/// Tab-separated records: the address and what it is, the DB, then one
/// `member` line per member touched (each with the `instance` it lies in)
/// and the `within` STRUCT or ARRAY.
fn print(addr: &Addr) -> Result<(), Failure> {
    let location = addr.location.replace('_', " ");
    outln!("address\t{}\t{location}\t{}", addr.address, addr.comment)?;
    let symbol = addr
        .symbol
        .as_ref()
        .map_or_else(String::new, |s| format!("\t\"{s}\""));
    outln!(
        "db\tDB{}{symbol}\t{}\t{} bytes",
        addr.db,
        addr.origin,
        addr.size
    )?;
    for member in &addr.members {
        print_member("member", member)?;
    }
    if let Some(within) = &addr.within {
        print_member("within", within)?;
    }
    Ok(())
}

fn print_member(record: &str, member: &Member) -> Result<(), Failure> {
    let p = &member.placed;
    let place = match p.bit {
        Some(bit) => format!("bit {}.{bit}", p.byte),
        None => format!("byte {}, {} bytes", p.byte, p.size),
    };
    outln!(
        "{record}\t{}\t{}\t{}\t{place}",
        member.full,
        p.positional,
        p.ty
    )?;
    if let Some(i) = &member.instance {
        outln!(
            "instance\t{}\t{}\t{}\tmember {}\t{}",
            i.shown,
            i.positional,
            i.block,
            i.member,
            i.member_positional
        )?;
    }
    Ok(())
}

fn origin_text(origin: DbOrigin) -> String {
    match origin {
        DbOrigin::Global => "global".to_owned(),
        DbOrigin::Fb(fb) => format!("instance of FB{fb}"),
        DbOrigin::Sfb(sfb) => format!("instance of SFB{sfb}"),
        DbOrigin::Udt(udt) => format!("global, UDT{udt}"),
    }
}

/// `DB15.DBW 6`, `DB15.DBX 2.3`.
fn spelled(at: DbAddress) -> String {
    let (letter, bit) = match at.width {
        Width::Bit => ('X', format!(".{}", at.bit)),
        Width::Byte => ('B', String::new()),
        Width::Word => ('W', String::new()),
        Width::Dword => ('D', String::new()),
    };
    format!("DB{}.DB{letter} {}{bit}", at.db, at.byte)
}

/// An absolute DB address as STL writes it (`DB15.DBW 6`, `DB15.DBX 2.3`,
/// with or without the space) or as SCL does (`DB15.DW6`, `DB15.DX[2, 3]`),
/// in any case.
pub fn parse_address(text: &str) -> Result<DbAddress, String> {
    let wrong = || {
        format!("{text}: not a DB address such as DB15.DBW 6, DB15.DBX 2.3, DB15.DBB 4, DB15.DBD 8")
    };
    let compact = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    let rest = compact.strip_prefix("DB").ok_or_else(wrong)?;
    let (db, rest) = rest.split_once('.').ok_or_else(wrong)?;
    let db = db.parse::<u16>().map_err(|_| wrong())?;
    let rest = rest.strip_prefix('D').ok_or_else(wrong)?;
    // `DBW` in STL, `DW` in SCL; `DB4` alone is SCL's byte 4
    let rest = match rest.strip_prefix('B') {
        Some(stl) if stl.starts_with(['X', 'B', 'W', 'D']) => stl,
        _ => rest,
    };
    let mut chars = rest.chars();
    let width = match chars.next() {
        Some('X') => Width::Bit,
        Some('B') => Width::Byte,
        Some('W') => Width::Word,
        Some('D') => Width::Dword,
        _ => return Err(wrong()),
    };
    let place = chars.as_str();
    let place = place
        .strip_prefix('[')
        .and_then(|p| p.strip_suffix(']'))
        .unwrap_or(place);
    let (byte, bit) = match place.split_once(['.', ',']) {
        Some((byte, bit)) => (byte, Some(bit)),
        None => (place, None),
    };
    let byte = byte.parse::<u16>().map_err(|_| wrong())?;
    let bit = match (width, bit) {
        (Width::Bit, Some(bit)) => bit.parse::<u8>().ok().filter(|bit| *bit < 8),
        (Width::Bit, None) => None,
        (_, None) => Some(0),
        (_, Some(_)) => None,
    }
    .ok_or_else(wrong)?;
    Ok(DbAddress {
        db,
        width,
        byte,
        bit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_several_addresses_on_the_command_line() {
        let split = |words: &[&str]| {
            let words = words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
            split_addresses(&words)
        };
        assert_eq!(split(&["DB15.DBW", "6"]), ["DB15.DBW 6"]);
        assert_eq!(
            split(&["DB15.DBW", "6", "db22.dbx", "102.0", "DB 15.DBD 8"]),
            ["DB15.DBW 6", "db22.dbx 102.0", "DB 15.DBD 8"]
        );
        assert_eq!(
            split(&["DB15.DBW6,", "DB15.DB4"]),
            ["DB15.DBW6", "DB15.DB4"]
        );
        assert_eq!(
            split(&["DB15.DX[244, 1]", "DB16.DW6"]),
            ["DB15.DX[244, 1]", "DB16.DW6"]
        );
        assert_eq!(split(&["MW", "6"]), ["MW 6"]);
    }

    #[test]
    fn empty_address_input_is_refused() {
        let words = |w: &[&str]| w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(parse_all(&words(&[])).is_err());
        assert!(parse_all(&words(&[""])).is_err());
        assert!(parse_all(&words(&["  , ; "])).is_err());
    }

    #[test]
    fn addr_json_is_always_one_array() {
        let addr = |address: &str| Addr {
            program: "00000001".into(),
            address: address.into(),
            db: 15,
            symbol: None,
            origin: "global".into(),
            size: 10,
            location: "whole",
            comment: "DB15.STAT0".into(),
            padding: false,
            within: None,
            members: Vec::new(),
        };
        let one: serde_json::Value =
            serde_json::from_str(&json_array(&[addr("DB15.DBW 0")]).unwrap()).unwrap();
        assert_eq!(one.as_array().map(Vec::len), Some(1));
        let two: serde_json::Value =
            serde_json::from_str(&json_array(&[addr("DB15.DBW 0"), addr("DB15.DBW 2")]).unwrap())
                .unwrap();
        assert_eq!(two.as_array().map(Vec::len), Some(2));
    }

    #[test]
    fn reads_an_address_as_stl_and_scl_write_it() {
        let cases = [
            ("DB15.DBW 6", Some((15, Width::Word, 6, 0))),
            ("DB15.DBW6", Some((15, Width::Word, 6, 0))),
            ("db15.dbx 2.3", Some((15, Width::Bit, 2, 3))),
            ("DB15.DBB 4", Some((15, Width::Byte, 4, 0))),
            ("DB15.DBD 8", Some((15, Width::Dword, 8, 0))),
            ("DB 15.DBD 8", Some((15, Width::Dword, 8, 0))),
            ("DB15.DX[244, 1]", Some((15, Width::Bit, 244, 1))),
            ("DB15.DB4", Some((15, Width::Byte, 4, 0))),
            ("DB15.DW 6", Some((15, Width::Word, 6, 0))),
            ("DB15.DBX 2", None),
            ("DB15.DBX 2.8", None),
            ("DB15.DBW 6.1", None),
            ("DB15.DBQ 6", None),
            ("MW 6", None),
            ("DB15.", None),
        ];
        for (text, want) in cases {
            let got = parse_address(text)
                .ok()
                .map(|a| (a.db, a.width, a.byte, a.bit));
            assert_eq!(got, want, "{text}");
        }
        let at = parse_address("db15.dbx2.3").unwrap();
        assert_eq!(spelled(at), "DB15.DBX 2.3");
    }
}
