//! `sclbench take-names`: after a "Take from CPU" replaced a global DB by
//! the CPU's positional layout, propose the backup's older names for its
//! members and write the chosen ones into the block as its next text edit.
//! Listing writes nothing; writing needs the hash of the text in force and
//! the backup block and either `--all-sure` or the paths to take. The CPU
//! is never touched.

pub mod callers;
mod list;
mod matcher;
mod proof;
mod sync;
pub(super) mod text;
mod write;

use crate::exit::Failure;
use crate::project::core::subblocks::code_subblock;
use callers::Caller;
use matcher::Offer;
use sclbench_db::{Edit, Rows, Store};
use sclbench_mc7::layout::ParsedText;
use sclbench_mc7::{DbOrigin, db_origin};
use sclbench_s7p::BlockType;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;

pub struct Request<'a> {
    pub project: &'a Path,
    pub block: &'a str,
    pub backup: Option<&'a str>,
    pub folder: Option<&'a str>,
    pub build: Option<&'a Path>,
    pub sync_file: Option<&'a Path>,
    pub json: bool,
    /// Accepted for compatibility; listing is the default and writes nothing.
    pub dry_run: bool,
    pub all_sure: bool,
    pub takes: &'a [String],
    pub expect: Option<&'a str>,
    pub allow_callers: bool,
}

struct Context {
    folder: String,
    generated: crate::project::build::Generated,
    text: String,
    force_id: Option<i64>,
    edits: Vec<Edit>,
}

struct Listed {
    matched: matcher::Matched,
    offers: Vec<Offer>,
    callers: Vec<Caller>,
    hash: String,
    backup_label: String,
    left_paths: Vec<String>,
    sync_only: bool,
    parsed: ParsedText,
    udts: BTreeMap<u16, String>,
}

fn store_error(e: sclbench_db::Error) -> Failure {
    Failure::input(e.to_string())
}

fn edit_error(req: &Request<'_>, e: sclbench_db::Error) -> Failure {
    super::store_error_for(req.project, e)
}

fn generated_for(
    req: &Request<'_>,
    store: &Store,
) -> Result<crate::project::build::Generated, Failure> {
    let ask = super::Ask {
        block: Some(req.block),
        folder: req.folder,
        action: super::Action::Show,
        proposed: false,
        build: req.build,
        note: "",
    };
    super::generated(req.project, store, &ask, req.block)
}

fn context(req: &Request<'_>, store: &Store) -> Result<Context, Failure> {
    kind_refusal(req, None)?;
    let generated = generated_for(req, store)?;
    kind_refusal(req, Some(&generated))?;
    let folder = generated.folder.clone();
    let current = super::in_force(store, &folder, req.block)?;
    let text = match &current {
        Some(edit) => edit.text.clone().unwrap_or_else(|| generated.text.clone()),
        None => generated.text.clone(),
    };
    let edits = store
        .edits(Some(&folder), Rows::Of(req.block))
        .map_err(store_error)?;
    Ok(Context {
        folder,
        generated,
        text,
        force_id: current.as_ref().map(|e| e.id),
        edits,
    })
}

fn kind_refusal(
    req: &Request<'_>,
    generated: Option<&crate::project::build::Generated>,
) -> Result<(), Failure> {
    let kind_word = |kind: BlockType| match kind {
        BlockType::Fb => "FB (its names live in its own interface and code)",
        BlockType::Fc => "FC (its names live in its own interface and code)",
        BlockType::Ob => "OB (its names live in its code)",
        BlockType::Udt => "UDT (its names live in the UDT declarations)",
        BlockType::Db => "DB",
        _ => "a block of this kind (its names live elsewhere)",
    };
    let folder = generated.map(|g| g.folder.as_str()).or(req.folder);
    let project = crate::project::open(req.project)?;
    let blocks = crate::project::project_blocks(&project, folder)?;
    if let Some(block) = blocks
        .iter()
        .find(|b| format!("{}{}", b.kind, b.number).eq_ignore_ascii_case(req.block))
    {
        if block.kind != BlockType::Db {
            return Err(Failure::input(format!(
                "{}: take-names supports global DBs only; {}",
                req.block,
                kind_word(block.kind)
            )));
        }
        if let Some(code) = code_subblock(block)
            && let Some(origin) = db_origin(&code.interface)
        {
            match origin {
                DbOrigin::Fb(fb) => {
                    return Err(Failure::input(format!(
                        "{}: take-names supports global DBs only; it is the instance DB of \
                         FB{fb}, whose names live in the FB",
                        req.block
                    )));
                }
                DbOrigin::Sfb(sfb) => {
                    return Err(Failure::input(format!(
                        "{}: take-names supports global DBs only; it is the instance DB of \
                         SFB{sfb}, whose names live in the SFB",
                        req.block
                    )));
                }
                DbOrigin::Udt(udt) => {
                    return Err(Failure::input(format!(
                        "{}: take-names supports global DBs only; it is a DB of UDT{udt}, \
                         whose names live in the UDT",
                        req.block
                    )));
                }
                DbOrigin::Global => {}
            }
        }
    }
    let Some(generated) = generated else {
        return Ok(());
    };
    if generated.kind != BlockType::Db {
        return Err(Failure::input(format!(
            "{}: take-names supports global DBs only; {}",
            req.block,
            kind_word(generated.kind)
        )));
    }
    // A generated text declaring `UDT n` is a DB of a UDT; one with
    // parameter sections is an instance DB.
    let refs_udt = generated
        .text
        .lines()
        .take_while(|l| !l.trim().eq_ignore_ascii_case("BEGIN"))
        .any(|l| l.trim().to_ascii_uppercase().starts_with("UDT "));
    if refs_udt {
        return Err(Failure::input(format!(
            "{} is a DB of a UDT: its names live in the UDT, not in this DB",
            req.block
        )));
    }
    let has_param_sections = generated.text.lines().any(|l| {
        let l = l.trim_start().to_ascii_uppercase();
        l.starts_with("VAR_INPUT") || l.starts_with("VAR_OUTPUT") || l.starts_with("VAR_IN_OUT")
    });
    if has_param_sections {
        return Err(Failure::input(format!(
            "{} is an instance DB: its names live in its FB, not in this DB",
            req.block
        )));
    }
    Ok(())
}

fn parse_db_name(block: &str) -> Option<u16> {
    let digits = block
        .strip_prefix("DB")
        .or_else(|| block.strip_prefix("db"))?;
    digits.parse().ok()
}

fn sha256_hex(text: &str, backup: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"takenames\0");
    h.update(text.as_bytes());
    h.update(b"\0");
    h.update(backup.as_bytes());
    let out = h.finalize();
    out.iter().map(|b| format!("{b:02x}")).collect()
}

fn refusal_json(req: &Request<'_>, reason: &str) -> serde_json::Value {
    serde_json::json!({
        "block": req.block,
        "ok": false,
        "refused": true,
        "reason": reason,
    })
}

fn refuse(req: &Request<'_>, reason: String) -> Result<(), Failure> {
    if req.json {
        let _ = outln!("{}", refusal_json(req, &reason));
        Err(Failure::input_reported())
    } else {
        Err(Failure::input(reason))
    }
}

/// `sclbench take-names`.
pub fn run(req: &Request<'_>) -> Result<(), Failure> {
    if !super::super::is_store(req.project) {
        return Err(Failure::input(format!(
            "{}: take-names keeps its edit in a .sclb",
            req.project.display()
        )));
    }
    let writing = req.all_sure || !req.takes.is_empty() || req.expect.is_some();
    if writing {
        write::write_run(req)
    } else {
        list::run_list(req)
    }
}
