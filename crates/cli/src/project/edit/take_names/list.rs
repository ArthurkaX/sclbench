//! Listing the backup's old names for the block in force.

use super::callers;
use super::matcher::{self, Offer, backup_block, backup_comments, backup_text, old_fields};
use super::sync::{SyncState, apply_sync_only, resolve_sync, sync_state};
use super::text;
use super::{Context, Listed, Request, context, parse_db_name, sha256_hex, store_error};
use crate::exit::Failure;
use crate::project::core::layout::{self, Field, ParsedText};
use crate::project::names::offline_names;
use sclbench_db::Store;
use sclbench_s7p::BlockType;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// `PATH:FOLDER` when the backup is a project with this block folder and
/// the spec names no folder itself; an explicit folder and a Windows drive
/// colon stay as they are.
fn backup_spec_for(backup: &str, folder: &str) -> String {
    let explicit = matches!(
        backup.rsplit_once(':'),
        Some((path, f))
            if !Path::new(backup).exists()
                && !path.is_empty()
                && !f.is_empty()
                && f.chars().all(|c| c.is_ascii_alphanumeric())
    );
    if explicit {
        return backup.to_owned();
    }
    let path = Path::new(backup);
    if path.exists() && crate::project::open_donor(path, Some(folder)).is_ok() {
        return format!("{backup}:{folder}");
    }
    backup.to_owned()
}

pub(super) fn list_from_backup(
    req: &Request<'_>,
    store: &Store,
    ctx: &Context,
) -> Result<Listed, Failure> {
    let db = parse_db_name(req.block)
        .ok_or_else(|| Failure::input(format!("{}: not a DB name (DB130)", req.block)))?;
    let Some(backup_spec) = req.backup else {
        return Ok(empty_listed(
            req,
            store,
            ctx,
            String::new(),
            "no backup path: give --backup PATH[:FOLDER] (the backup the take made); no names to propose".into(),
        ));
    };
    let project = crate::project::open(req.project)?;
    let donor_spec = backup_spec_for(backup_spec, &ctx.folder);
    let backup_spec = donor_spec.as_str();
    let donors = match offline_names::donors(&project, backup_spec) {
        Ok(donors) => donors,
        Err(e) => {
            return Ok(empty_listed(
                req,
                store,
                ctx,
                backup_spec.to_owned(),
                format!("backup {backup_spec}: {}; no names to propose", e.message()),
            ));
        }
    };
    let Some(donor) = backup_block(&donors, u32::from(db)) else {
        let why = format!("the backup {backup_spec} has no DB{db}: no names to propose");
        return Ok(empty_listed(req, store, ctx, donors.label.clone(), why));
    };
    if donor.kind != BlockType::Db {
        let why = format!(
            "the backup block for {} is a {}, not a DB: no names to propose",
            req.block, donor.kind
        );
        return Ok(empty_listed(req, store, ctx, donors.label.clone(), why));
    }
    let Some(backup_text) = backup_text(donor) else {
        let why = format!("the backup DB{db} has no declaration text: no names to propose");
        return Ok(empty_listed(req, store, ctx, donors.label.clone(), why));
    };
    let parsed = layout::parse_declarations_text(&ctx.text)
        .map_err(|e| Failure::input(format!("{}: {e}", req.block)))?;
    if !parsed.errors.is_empty() {
        return Err(Failure::input(format!(
            "{}: the text in force has an unread declaration: {}",
            req.block,
            parsed.errors.join("; ")
        )));
    }
    let current_fields = layout::fields(&parsed, &donors.udts)
        .map_err(|e| Failure::input(format!("{}: {e}", req.block)))?;
    let comments = backup_comments(donor, &donors.udts);
    let old = match old_fields(donor, &donors, &comments) {
        Ok(old) => old,
        Err(e) => {
            return Ok(empty_listed(
                req,
                store,
                ctx,
                donors.label.clone(),
                format!("backup DB{db}: {e}; no names to propose"),
            ));
        }
    };
    let matched = matcher::match_trees(&old, &current_fields, &comments);
    let hash = sha256_hex(&ctx.text, &backup_text);
    let mut left_paths = Vec::new();
    let mut flat = Vec::new();
    fn walk<'a>(fs: &'a [Field], out: &mut Vec<&'a Field>) {
        for f in fs {
            f.walk(out);
        }
    }
    walk(&current_fields, &mut flat);
    for f in &flat {
        if text::positional_name(&f.name) {
            left_paths.push(f.path.clone());
        }
    }
    let offers = matched.offers.clone();
    let all_paths: Vec<String> = offers.iter().map(|o| o.var.clone()).collect();
    let callers = callers::scan(store, &ctx.folder, req.block, db, &all_paths, req.sync_file);
    Ok(Listed {
        matched,
        offers,
        callers,
        hash,
        backup_label: donors.label.clone(),
        left_paths,
        sync_only: false,
        parsed,
        udts: donors.udts.clone(),
    })
}

impl Listed {
    fn with_reason(mut self, why: String) -> Self {
        self.matched.first_difference = Some(why);
        self
    }
}

fn empty_listed(
    req: &Request<'_>,
    store: &Store,
    ctx: &Context,
    label: String,
    why: String,
) -> Listed {
    let all_paths: Vec<String> = Vec::new();
    let db = parse_db_name(req.block);
    let callers = db
        .map(|db| callers::scan(store, &ctx.folder, req.block, db, &all_paths, req.sync_file))
        .unwrap_or_default();
    Listed {
        matched: matcher::Matched::default(),
        offers: Vec::new(),
        callers,
        hash: sha256_hex(&ctx.text, ""),
        backup_label: label,
        left_paths: Vec::new(),
        sync_only: false,
        parsed: ParsedText::default(),
        udts: BTreeMap::new(),
    }
    .with_reason(why)
}

fn list_json(
    req: &Request<'_>,
    ctx: &Context,
    listed: &Listed,
    reason: Option<&str>,
    sync_error: Option<&str>,
) -> serde_json::Value {
    let members: Vec<_> = listed
        .offers
        .iter()
        .map(|o| {
            serde_json::json!({
                "var": o.var,
                "old": o.old,
                "old_path": o.old_path,
                "type": o.ty,
                "size": o.size,
                "byte": o.byte,
                "bit": o.bit,
                "address": o.address,
                "comment": o.comment,
                "left": o.left,
                "sure": o.sure,
                "reason": o.reason,
            })
        })
        .collect();
    serde_json::json!({
        "block": req.block,
        "folder": ctx.folder,
        "backup": listed.backup_label,
        "text_hash": listed.hash,
        "sure": listed.matched.sure,
        "unsure": listed.matched.unsure,
        "left": listed.matched.left,
        "left_paths": listed.left_paths,
        "members": members,
        "callers": listed.callers,
        "first_difference": listed.matched.first_difference,
        "reason": reason,
        "sync_only": listed.sync_only,
        "sync_file_error": sync_error,
    })
}

fn print_list_text(req: &Request<'_>, ctx: &Context, listed: &Listed, reason: Option<&str>) {
    let _ = outln!(
        "{}\t{}\ttext_hash {}\tsure {}\tunsure {}\tleft {}",
        ctx.folder,
        req.block,
        listed.hash,
        listed.matched.sure,
        listed.matched.unsure,
        listed.matched.left
    );
    if let Some(why) = listed
        .matched
        .first_difference
        .as_deref()
        .filter(|w| !w.is_empty())
    {
        let _ = outln!("structure: {why}");
    }
    if let Some(why) = reason {
        let _ = outln!("{why}");
    }
    let sure: Vec<&Offer> = listed.offers.iter().filter(|o| o.sure).collect();
    let unsure: Vec<&Offer> = listed.offers.iter().filter(|o| !o.sure).collect();
    let _ = outln!("sure ({})", sure.len());
    for o in &sure {
        print_offer(o);
    }
    let _ = outln!("unsure ({})", unsure.len());
    for o in &unsure {
        print_offer(o);
    }
    if !listed.left_paths.is_empty() && listed.offers.is_empty() {
        let _ = outln!("left: {}", listed.left_paths.join(", "));
    }
    if listed.matched.left > 0 && !listed.sync_only {
        let _ = outln!(
            "left {}: name the rest with `sclbench edit` (the model path reads the original)",
            listed.matched.left
        );
    }
    if !listed.callers.is_empty() {
        let _ = outln!("callers ({})", listed.callers.len());
        for c in &listed.callers {
            let where_ = match (&c.file, c.edit, &c.block) {
                (Some(file), _, _) => format!("{file}:{}", c.line),
                (None, Some(id), Some(block)) => format!("{block} edit #{id}:{}", c.line),
                (None, Some(id), None) => format!("edit #{id}:{}", c.line),
                _ => format!("line {}", c.line),
            };
            let _ = outln!(
                "\t{}\t{}\t{}\t{}",
                where_,
                c.path,
                c.text,
                c.block.as_deref().unwrap_or("-")
            );
        }
    }
}

fn print_offer(o: &Offer) {
    let mut line = format!(
        "  {} -> {}\t{}\t{}\t{}",
        o.var, o.old, o.old_path, o.ty, o.address
    );
    if let Some(comment) = &o.comment {
        line.push_str(&format!(" // {comment}"));
    }
    if let Some(reason) = &o.reason {
        line.push_str(&format!("  [{reason}]"));
    }
    let _ = outln!("{line}");
}

pub(super) fn select_paths(req: &Request<'_>, listed: &Listed) -> Result<Vec<String>, String> {
    let mut chosen: BTreeSet<String> = BTreeSet::new();
    if req.all_sure {
        for o in &listed.offers {
            if o.sure {
                chosen.insert(o.var.clone());
            }
        }
    }
    for take in req.takes {
        let take = take.trim();
        if take.is_empty() {
            return Err("--take needs a member path such as STAT0.STAT1".into());
        }
        if !listed
            .offers
            .iter()
            .any(|o| o.var.eq_ignore_ascii_case(take))
        {
            return Err(format!(
                "{take} is not in the list: take-names takes only the names listed; \
                 other names belong to `sclbench edit`"
            ));
        }
        if let Some(o) = listed
            .offers
            .iter()
            .find(|o| o.var.eq_ignore_ascii_case(take))
        {
            chosen.insert(o.var.clone());
        }
    }
    if chosen.is_empty() && !req.all_sure && !req.takes.is_empty() {
        return Err("no member selected".into());
    }
    Ok(chosen.into_iter().collect())
}

pub(super) fn run_list(req: &Request<'_>) -> Result<(), Failure> {
    let store = Store::open(req.project).map_err(store_error)?;
    let ctx = context(req, &store)?;
    let raw_sync = sync_state(req, &ctx);
    let mut listed = list_from_backup(req, &store, &ctx)?;
    let sync = resolve_sync(req, raw_sync, &ctx, &listed);
    apply_sync_only(&mut listed, matches!(sync, SyncState::Previous));
    let sync_error = match &sync {
        SyncState::Mismatch(why) | SyncState::Missing(why) => Some(why.as_str()),
        _ => None,
    };
    let reason = if listed.offers.is_empty() && listed.sync_only {
        Some(
            "the edit in force already has the names; the sync file holds the text before it: \
             confirm to update the file"
                .into(),
        )
    } else if listed.offers.is_empty() {
        listed
            .matched
            .first_difference
            .clone()
            .or_else(|| Some("no member matches the backup by address and type".into()))
    } else {
        None
    };
    if req.json {
        let v = list_json(req, &ctx, &listed, reason.as_deref(), sync_error);
        outln!("{}", v)?;
    } else {
        print_list_text(req, &ctx, &listed, reason.as_deref());
        if let Some(why) = sync_error {
            let _ = outln!("{why}");
        }
    }
    Ok(())
}
