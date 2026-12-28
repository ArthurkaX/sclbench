//! Writing the chosen names as the block's next edit, with the sync file.

use super::callers;
use super::list::{list_from_backup, select_paths};
use super::matcher::Offer;
use super::proof;
use super::sync::{
    SyncState, TAKE_NAMES_NOTE, apply_sync_only, finish_sync, prepare_sync, resolve_sync,
    sync_state, sync_text,
};
use super::text;
use super::{Context, Listed, Request, context, edit_error, parse_db_name, refuse, store_error};
use crate::exit::Failure;
use sclbench_db::{NewEdit, Store};
use sclbench_mc7::layout::{Node, layout_equal_text};
use std::collections::{BTreeMap, BTreeSet};

fn find_node<'a>(nodes: &'a [Node], path: &str) -> Option<&'a Node> {
    for n in nodes {
        if n.path == path {
            return Some(n);
        }
        if let Some(found) = find_node(&n.children, path) {
            return Some(found);
        }
    }
    None
}

fn check_sync_usable(req: &Request<'_>, sync: &SyncState) -> Result<(), Failure> {
    let Some(path) = req.sync_file else {
        return Ok(());
    };
    match sync {
        SyncState::Mismatch(why) => refuse(req, format!("{why}: nothing written")),
        SyncState::Missing(why) => refuse(
            req,
            format!(
                "sync file {} not usable: {why}; nothing written",
                path.display()
            ),
        ),
        _ => Ok(()),
    }
}

fn write_sync_only(req: &Request<'_>, ctx: &Context, listed: &Listed) -> Result<(), Failure> {
    let path = req
        .sync_file
        .ok_or_else(|| Failure::input("no sync file"))?;
    // For sync-only the old text is the file's current text (the text before the names).
    let file_now = sync_text(path).map_err(|e| Failure::input(format!("sync file: {e}")))?;
    let pending = prepare_sync(path, req.block, &file_now, &ctx.text)
        .map_err(|e| Failure::input(format!("sync file not written: {e}; nothing written")))?;
    let result = finish_sync(pending);
    let note = match &result {
        Ok(()) => "the edit in force already has the names; the sync file was updated".to_string(),
        Err(why) => format!(
            "the .sclb has the names (the edit in force) and the sync file does not: {why}; \
             row 1 would now record the old text as a newer edit; run M again to update the file"
        ),
    };
    let value = serde_json::json!({
        "block": req.block,
        "folder": ctx.folder,
        "ok": result.is_ok(),
        "written": result.is_ok(),
        "edit": serde_json::Value::Null,
        "names_taken": 0,
        "sync_only": true,
        "names": [],
        "left": listed.matched.left,
        "sync_file": {"path": path.display().to_string(), "updated": result.is_ok(), "error": result.as_ref().err()},
        "sync_file_updated": result.is_ok(),
        "note": note,
        "reason": result.as_ref().err(),
    });
    if req.json {
        outln!("{}", value)?;
    }
    match result {
        Ok(()) => {
            if !req.json {
                outln!("sync file updated: {}", path.display())?;
            }
            Ok(())
        }
        Err(_) if req.json => Err(Failure::input_reported()),
        Err(_) => Err(Failure::input(note)),
    }
}

fn refuse_callers(req: &Request<'_>, callers: &[callers::Caller]) -> Result<(), Failure> {
    if callers.is_empty() || req.allow_callers {
        return Ok(());
    }
    let names: Vec<String> = callers
        .iter()
        .take(8)
        .map(|c| {
            let where_ = c
                .file
                .clone()
                .or_else(|| c.block.clone())
                .unwrap_or_else(|| "?".into());
            format!("{where_} line {} ({})", c.line, c.path)
        })
        .collect();
    let more = if callers.len() > 8 {
        format!(" and {} more", callers.len() - 8)
    } else {
        String::new()
    };
    refuse(
        req,
        format!(
            "other sources name these members by their positional path: {}{more}; \
             use --allow-callers to write anyway",
            names.join(", ")
        ),
    )
}

struct Rename {
    skipped_comments: Vec<String>,
    new_text: String,
    report: proof::Report,
}

fn build_rename(
    req: &Request<'_>,
    ctx: &Context,
    listed: &Listed,
    selected: &[String],
) -> Result<Rename, Failure> {
    let by_var: BTreeMap<&str, &Offer> =
        listed.offers.iter().map(|o| (o.var.as_str(), o)).collect();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut comments: BTreeMap<String, String> = BTreeMap::new();
    let mut skipped_comments: Vec<String> = Vec::new();
    for path in selected {
        let Some(offer) = by_var.get(path.as_str()) else {
            refuse(req, format!("{path} is not in the list: list again"))?;
            unreachable!()
        };
        if let Some(ch) = crate::text::cp1252_missing(&offer.old) {
            refuse(
                req,
                format!("the name {} has no place in cp1252: {ch:?}", offer.old),
            )?;
            unreachable!()
        }
        names.insert(path.clone(), offer.old.clone());
        if let Some(comment) = &offer.comment {
            let node = find_node(&listed.parsed.roots, path);
            let has = node.is_some_and(|n| n.has_comment);
            if !has {
                if crate::text::cp1252_missing(comment).is_some() {
                    skipped_comments.push(format!("{path}: {comment}"));
                } else {
                    comments.insert(path.clone(), comment.clone());
                }
            }
        }
    }
    let new_text = text::rename_text(&listed.parsed, &names, &comments)
        .map_err(|why| Failure::input(format!("{}: {why}; nothing written", req.block)))?;
    let expected = proof::Expected {
        names: names.clone(),
        comments: comments.clone(),
    };
    let report = proof::prove(&ctx.text, &new_text, &listed.udts, &expected).map_err(|why| {
        Failure::input(format!(
            "the renamed text did not prove equal to the text in force: {why}; nothing written"
        ))
    })?;
    Ok(Rename {
        skipped_comments,
        new_text,
        report,
    })
}

fn check_text(req: &Request<'_>, ctx: &Context, new_text: &str) -> Result<(), Failure> {
    super::super::check(new_text, req.block, &ctx.generated)
        .map_err(|why| Failure::input(format!("{}: {why}; nothing written", req.block)))?;
    let mut session = crate::project::build::Session::open(req.project, req.folder, false)?;
    let candidate = session
        .candidate(&ctx.generated, req.block, new_text)
        .map_err(|e| Failure::input(format!("{}; nothing written", e.message())))?;
    if let Some(why) = candidate.call_error {
        return Err(Failure::input(format!(
            "{}: {why}; nothing written",
            req.block
        )));
    }
    if candidate.stale.is_empty() {
        return Ok(());
    }
    // STEP 7 holds the taken layout (`ctx.text`): a rename that keeps that layout
    // leaves the copies reading it as stale there already, not newly stale.
    let same = layout_equal_text(new_text, &ctx.text, &session.udts(&ctx.folder))
        .map_err(|why| Failure::input(format!("{}: {why}; nothing written", req.block)))?;
    if same {
        return Ok(());
    }
    let list: Vec<String> = (candidate.stale.iter())
        .take(6)
        .map(|s| format!("{} ({})", s.block, s.against))
        .collect();
    refuse(
        req,
        format!(
            "an edit changing what copied blocks were compiled against: {}; \
             refine the names with `sclbench edit`",
            list.join(", ")
        ),
    )
}

fn prepare_pending(
    req: &Request<'_>,
    sync_given: bool,
    new_text: &str,
) -> Result<Option<super::sync::PendingSync>, Failure> {
    let Some(path) = req.sync_file.filter(|_| sync_given) else {
        return Ok(None);
    };
    let old_text =
        sync_text(path).map_err(|e| Failure::input(format!("sync file {e}; nothing written")))?;
    prepare_sync(path, req.block, &old_text, new_text)
        .map(Some)
        .map_err(|e| Failure::input(format!("sync file not written: {e}; nothing written")))
}

struct Written<'a> {
    listed: &'a Listed,
    selected: &'a [String],
    callers: Vec<callers::Caller>,
    renamed: Rename,
    edit_id: i64,
    sync_result: Option<Result<(), String>>,
    sync_given: bool,
}

fn finish_write(req: &Request<'_>, ctx: &Context, written: Written<'_>) -> Result<(), Failure> {
    let Written {
        listed,
        selected,
        callers,
        renamed,
        edit_id,
        sync_result,
        sync_given,
    } = written;
    let sync_still_old = req
        .sync_file
        .filter(|_| sync_given)
        .is_some_and(|_| sync_result.as_ref().is_some_and(|r| r.is_err()));
    let selected_set: BTreeSet<&str> = selected.iter().map(String::as_str).collect();
    let left_after = listed.matched.left.saturating_sub(
        listed
            .offers
            .iter()
            .filter(|o| selected_set.contains(o.var.as_str()) && o.left)
            .count(),
    );
    let sync_path = req
        .sync_file
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let result_msg = match &sync_result {
        Some(Ok(())) => format!("sync file updated: {sync_path}"),
        Some(Err(why)) => format!(
            "the .sclb has the names (edit #{edit_id}) and the sync file does not ({sync_path}): \
             {why}; row 1 would now record the old text as a newer edit; run M again to update \
             the file"
        ),
        None => "sync file not updated (no --sync-file given)".into(),
    };
    let value = serde_json::json!({
        "block": req.block,
        "folder": ctx.folder,
        "written": true,
        "edit": edit_id,
        "names_taken": selected.len(),
        "names": selected,
        "left": left_after,
        "text_hash": listed.hash,
        "comments_copied": renamed.report.comments_copied,
        "comments_skipped": renamed.skipped_comments,
        "callers": callers,
        "callers_kept": !callers.is_empty() && req.allow_callers,
        "sync_file": match (&req.sync_file, &sync_result, sync_given) {
            (Some(p), Some(Ok(())), _) => serde_json::json!({"path": p.display().to_string(), "updated": true}),
            (Some(p), Some(Err(e)), _) => serde_json::json!({"path": p.display().to_string(), "updated": false, "error": e}),
            (Some(p), None, true) => serde_json::json!({"path": p.display().to_string(), "updated": false}),
            _ => serde_json::json!(null),
        },
        "sync_file_updated": matches!(sync_result, Some(Ok(()))),
        "sync_file_failed": sync_still_old,
        "reason": match &sync_result {
            Some(Err(e)) => serde_json::Value::String(e.clone()),
            _ => serde_json::Value::Null,
        },
        "note": result_msg,
        "proof": {"ok": true, "comments": renamed.report.comments_copied},
    });
    if req.json {
        outln!("{}", value)?;
    } else {
        outln!(
            "{}\t{}\tedit #{edit_id} kept ({} names from backup {})",
            ctx.folder,
            req.block,
            selected.len(),
            listed.backup_label
        )?;
        if !renamed.report.comments_copied.is_empty() {
            outln!(
                "comments copied: {}",
                renamed.report.comments_copied.join("; ")
            )?;
        }
        for skipped in &renamed.skipped_comments {
            outln!("comment left out (cp1252): {skipped}")?;
        }
        for c in &callers {
            let where_ = c
                .file
                .clone()
                .or_else(|| c.block.clone())
                .unwrap_or_else(|| "?".into());
            outln!("caller still names {}\t{} line {}", c.path, where_, c.line)?;
        }
        outln!("{result_msg}")?;
    }
    if sync_result.as_ref().is_some_and(|r| r.is_err()) {
        // The edit stays and its JSON above is kept; the failure exits 1.
        return Err(Failure::input_reported());
    }
    Ok(())
}

pub(super) fn write_run(req: &Request<'_>) -> Result<(), Failure> {
    let mut store = Store::open(req.project).map_err(store_error)?;
    let ctx = context(req, &store)?;
    let raw_sync = sync_state(req, &ctx);
    check_sync_usable(req, &raw_sync)?;
    let mut listed = list_from_backup(req, &store, &ctx)?;
    let sync = resolve_sync(req, raw_sync, &ctx, &listed);
    check_sync_usable(req, &sync)?;
    let sync_given = matches!(sync, SyncState::Match | SyncState::Previous);
    apply_sync_only(&mut listed, matches!(sync, SyncState::Previous));
    let expect = req
        .expect
        .ok_or_else(|| Failure::input("writing needs --expect HASH (the text_hash of the list)"))?;
    if !listed.hash.eq_ignore_ascii_case(expect.trim()) {
        return refuse(
            req,
            "the block text changed since the list: list again".into(),
        );
    }
    if listed.sync_only {
        return write_sync_only(req, &ctx, &listed);
    }
    if listed.offers.is_empty() {
        let why = listed
            .matched
            .first_difference
            .clone()
            .unwrap_or_else(|| "no member matches the backup".into());
        return refuse(req, format!("{why}: nothing to write"));
    }
    let selected = select_paths(req, &listed).map_err(Failure::input)?;
    if selected.is_empty() {
        return refuse(
            req,
            "no member selected: use --all-sure or --take PATH".into(),
        );
    }
    let db = parse_db_name(req.block).unwrap_or(0);
    let callers = callers::scan(&store, &ctx.folder, req.block, db, &selected, req.sync_file);
    refuse_callers(req, &callers)?;
    let renamed = build_rename(req, &ctx, &listed, &selected)?;
    check_text(req, &ctx, &renamed.new_text)?;
    let pending = prepare_pending(req, sync_given, &renamed.new_text)?;
    let note = format!("{TAKE_NAMES_NOTE}{}", listed.backup_label);
    let edit_id = store
        .add_edit(&NewEdit {
            folder: &ctx.folder,
            block: req.block,
            text: Some(&renamed.new_text),
            base: &ctx.generated.text,
            note: &note,
        })
        .map_err(|e| {
            if let Some(p) = &pending {
                let _ = std::fs::remove_file(&p.temp);
            }
            edit_error(req, e)
        })?;
    let sync_result = pending.map(finish_sync);
    finish_write(
        req,
        &ctx,
        Written {
            listed: &listed,
            selected: &selected,
            callers,
            renamed,
            edit_id,
            sync_result,
            sync_given,
        },
    )
}
