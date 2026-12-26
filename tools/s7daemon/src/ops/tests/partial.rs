//! A source of many blocks with one changed: only that block compiles, through a temporary
//! source, and the source STEP 7 holds under the file's name ends with the disk's text.

use super::*;

pub(super) const SRC: &str = "view/S7_Program/Sources/batch002.scl";
pub(super) const BASE: &str = "{ S7_language := 'x' }\nFUNCTION FC1 : VOID\nBEGIN\nEND_FUNCTION\n\n{ S7_language := 'x' }\nFUNCTION FC2 : VOID\nBEGIN\nEND_FUNCTION\n\n{ S7_language := 'y' }\nFUNCTION_BLOCK FB3\nBEGIN\nEND_FUNCTION_BLOCK\n";

/// `batch002` of three blocks compiled in STEP 7 and exported.
pub(super) fn batch() -> (Tmp, SyncDir, ProjectRef, Fake) {
    batch_named("partial")
}

/// [`batch`] in a scratch folder of its own `tag`.
pub(super) fn batch_named(tag: &str) -> (Tmp, SyncDir, ProjectRef, Fake) {
    let (t, sync, project) = setup(tag);
    let mut s7 = Fake::new(&[]);
    s7.use_snapshot = true;
    for b in ["FC1", "FC2", "FB3"] {
        s7.scl_blocks.insert(b.into());
        s7.block_seq.insert(b.into(), 1);
        s7.block_ts.insert(b.into(), 100);
    }
    s7.add_source("batch002", SourceKind::Scl, BASE);
    s7.sources.get_mut("batch002").unwrap().timestamp_ms = Some(100);
    let r = export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    assert!(r.ok, "{r:?}");
    assert_eq!(disk(&sync, SRC).replace("\r\n", "\n"), BASE);
    (t, sync, project, s7)
}

fn run(sync: &SyncDir, project: &ProjectRef, s7: &mut Fake) -> Report {
    import(
        sync,
        project,
        s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        false,
    )
    .unwrap()
}

/// Nothing of the temporary source stays in STEP 7.
fn no_temp(s7: &Fake) {
    assert_eq!(
        s7.sources.keys().collect::<Vec<_>>(),
        ["batch002"],
        "temporary source left"
    );
}

#[test]
fn one_changed_block_of_three_is_the_only_one_compiled() {
    let (_t, sync, project, mut s7) = batch();
    let new = BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n// note\n",
    );
    edit(&sync, SRC, &new);
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "verified")]);
    let note = &r.items[0].note;
    assert!(
        note.contains("batch002: FC2 compiled (1 of 3 blocks changed)"),
        "{note}"
    );
    assert_eq!(s7.compiles, ["s7sync_batch002"]);
    assert!(s7.source_writes.is_empty(), "the whole source was compiled");
    assert_eq!(s7.block_seq["FC2"], 2);
    assert_eq!((s7.block_seq["FC1"], s7.block_seq["FB3"]), (1, 1));
    assert_eq!(s7.sources["batch002"].text, new);
    no_temp(&s7);
    // the next run finds nothing to do
    assert!(run(&sync, &project, &mut s7).items.is_empty());
}

#[test]
fn a_change_outside_the_blocks_compiles_nothing() {
    let (_t, sync, project, mut s7) = batch();
    let new = format!("{BASE}\n// the end\n");
    edit(&sync, SRC, &new);
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "verified")]);
    assert!(
        r.items[0].note.contains("none compiled"),
        "{}",
        r.items[0].note
    );
    assert!(s7.compiles.is_empty() && s7.source_writes.is_empty());
    assert_eq!(s7.sources["batch002"].text, new);
    assert_eq!(
        (
            s7.block_seq["FC1"],
            s7.block_seq["FC2"],
            s7.block_seq["FB3"]
        ),
        (1, 1, 1)
    );
}

#[test]
fn a_compile_error_in_the_changed_part_leaves_the_old_source() {
    let (_t, sync, project, mut s7) = batch();
    let new = BASE.replace(
        "BEGIN\nEND_FUNCTION\n\n{ S7_language := 'y' }",
        "BEGIN\nNOT_COMPILED\nEND_FUNCTION\n\n{ S7_language := 'y' }",
    );
    edit(&sync, SRC, &new);
    let r = run(&sync, &project, &mut s7);
    assert!(!r.ok);
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "not-written")]);
    assert_eq!(s7.sources["batch002"].text, BASE);
    assert_eq!(s7.block_seq["FC2"], 1);
    no_temp(&s7);
}

#[test]
fn without_the_rust_helper_the_source_is_written_whole() {
    let (_t, sync, project, mut s7) = batch();
    s7.add_refused = true;
    let new = BASE.replace("FB3\nBEGIN\n", "FB3\nBEGIN\n// note\n");
    edit(&sync, SRC, &new);
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "verified")]);
    assert_eq!(s7.source_writes, ["batch002"]);
    assert_eq!(s7.sources["batch002"].text, new);
}

/// A compile that reports an error and moves no block: the source STEP 7 holds is the old one
/// again (the whole text had been put into it after the compile).
#[test]
fn a_compile_that_moves_no_block_puts_the_old_source_back() {
    let (_t, sync, project, mut s7) = batch();
    s7.compile_lies = true;
    s7.compile_output = Some("E: L 00002 C 00003: syntax error\nResult: 1 Error(s)\n".into());
    edit(
        &sync,
        SRC,
        &BASE.replace("FB3\nBEGIN\n", "FB3\nBEGIN\n// x\n"),
    );
    let r = run(&sync, &project, &mut s7);
    assert!(!r.ok);
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "not-written")]);
    assert!(
        r.items[0].note.contains("previous source restored"),
        "{}",
        r.items[0].note
    );
    assert_eq!(s7.sources["batch002"].text, BASE);
    no_temp(&s7);
}

/// An interface change's pieces: FC233 and FB233 unchanged, FC240 that calls FB233, its
/// instance DB DB233, and an unrelated FC270 (a holder FB300 when `holder`).
fn iface_base(caller: &str, holder: bool) -> String {
    let mut out = String::from(
        "{ S7_language := 'x' }\nFUNCTION FC233 : VOID\nBEGIN\nEND_FUNCTION\n\n\
{ S7_language := 'y' }\nFUNCTION_BLOCK FB233\nBEGIN\nEND_FUNCTION_BLOCK\n\n\
{ S7_language := 'z' }\nFUNCTION FC240 : VOID\nBEGIN\n",
    );
    out.push_str(caller);
    out += "END_FUNCTION\n\n";
    out += "{ S7_language := 'w' }\nDATA_BLOCK DB 233\n FB 233\nBEGIN\nEND_DATA_BLOCK\n\n";
    if holder {
        out += "{ S7_language := 'u' }\nFUNCTION_BLOCK FB300\nVAR\n  inn : FB233;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n\n";
    }
    out += "{ S7_language := 'v' }\nFUNCTION FC270 : VOID\nBEGIN\nEND_FUNCTION\n";
    out
}

/// FB233 gained a VAR_INPUT: its declaration part changed.
fn iface_new(base: &str) -> String {
    base.replace(
        "FUNCTION_BLOCK FB233\nBEGIN",
        "FUNCTION_BLOCK FB233\nVAR_INPUT\n  n : INT;\nEND_VAR\nBEGIN",
    )
}

/// [`batch`] five blocks long (six with `holder`), `batch004` with FC300 along when `other`.
fn iface_batch(
    tag: &str,
    base: &str,
    scls: &[&str],
    others: &[(&str, &str)],
) -> (Tmp, SyncDir, ProjectRef, Fake) {
    let (t, sync, project) = setup(tag);
    let mut s7 = Fake::new(&[(
        "DB233",
        "DATA_BLOCK DB 233\n FB 233\nBEGIN\nEND_DATA_BLOCK\n",
    )]);
    s7.use_snapshot = true;
    for b in scls {
        s7.scl_blocks.insert((*b).into());
        s7.block_seq.insert((*b).into(), 1);
        s7.block_ts.insert((*b).into(), 100);
    }
    s7.block_ts.insert("DB233".into(), 100);
    s7.add_source("batch002", SourceKind::Scl, base);
    for (name, text) in others {
        s7.add_source(name, SourceKind::Scl, text);
        s7.sources.get_mut(*name).unwrap().timestamp_ms = Some(100);
    }
    s7.sources.get_mut("batch002").unwrap().timestamp_ms = Some(100);
    let r = export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    assert!(r.ok, "{r:?}");
    assert_eq!(disk(&sync, SRC).replace("\r\n", "\n"), base);
    (t, sync, project, s7)
}

/// FC240 calls FB233 by number.
const CALL_FB: &str = "  FB233;\n";
/// FC240 calls FB233 by its symbol; FB233's symbol is Mot233.
const CALL_SYM: &str = "  call \"Mot233\";\n";
/// FB233 named in a comment and in a 'literal' only: no code names it.
const CALL_WORDS: &str = "  // FB233 is a word of a comment here\n  x := 'FB233';\n";

#[test]
fn an_interface_change_compiles_its_callers_and_its_instance_db() {
    let base = iface_base(CALL_FB, false);
    let (_t, sync, project, mut s7) =
        iface_batch("iface", &base, &["FC233", "FB233", "FC240", "FC270"], &[]);
    edit(&sync, SRC, &iface_new(&base));
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "verified")]);
    let note = r.items[0].note.clone();
    assert!(
        note.contains(
            "batch002: FB233 compiled (1 of 5 blocks changed); interface changed, compiled with it: FC240, DB233",
        ),
        "{note}"
    );
    assert_eq!(s7.compiles, ["s7sync_batch002"]);
    assert_eq!(
        (
            s7.block_seq["FB233"],
            s7.block_seq["FC240"],
            s7.block_seq["DB233"]
        ),
        (2, 2, 2)
    );
    assert_eq!((s7.block_seq["FC233"], s7.block_seq["FC270"]), (1, 1));
    no_temp(&s7);
    // the next run finds nothing to do
    assert!(run(&sync, &project, &mut s7).items.is_empty());
}

#[test]
fn a_multi_instance_holder_compiles_with_the_interface_change() {
    let base = iface_base(CALL_FB, true);
    let (_t, sync, project, mut s7) = iface_batch(
        "iface-holder",
        &base,
        &["FC233", "FB233", "FC240", "FB300", "FC270"],
        &[],
    );
    edit(&sync, SRC, &iface_new(&base));
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    let note = r.items[0].note.clone();
    assert!(
        note.contains(
            "batch002: FB233 compiled (1 of 6 blocks changed); interface changed, compiled with it: FC240, DB233, FB300",
        ),
        "{note}"
    );
    assert_eq!(s7.block_seq["FB300"], 2);
}

#[test]
fn a_call_by_symbol_compiles_the_caller() {
    let base = iface_base(CALL_SYM, false);
    let (_t, sync, project, mut s7) = iface_batch(
        "iface-sym",
        &base,
        &["FC233", "FB233", "FC240", "FC270"],
        &[],
    );
    s7.symbols.insert("FB233".into(), "Mot233".into());
    edit(&sync, SRC, &iface_new(&base));
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    let note = r.items[0].note.clone();
    assert!(
        note.contains("interface changed, compiled with it: FC240, DB233"),
        "{note}"
    );
    assert_eq!((s7.block_seq["FC240"], s7.block_seq["DB233"]), (2, 2));
}

#[test]
fn a_name_in_a_comment_or_literal_calls_for_nothing() {
    let base = iface_base(CALL_WORDS, false);
    let (_t, sync, project, mut s7) = iface_batch(
        "iface-words",
        &base,
        &["FC233", "FB233", "FC240", "FC270"],
        &[],
    );
    edit(&sync, SRC, &iface_new(&base));
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    let note = r.items[0].note.clone();
    assert!(
        note.contains("interface changed, compiled with it: DB233"),
        "{note}"
    );
    assert_eq!((s7.block_seq["FC240"], s7.block_seq["DB233"]), (1, 2));
}

/// Only a comment of the declaration part and its whitespace go: no caller for it.
#[test]
fn a_comment_of_the_declarations_only_adds_no_caller() {
    let base = iface_base(CALL_FB, false).replace(
        "FUNCTION_BLOCK FB233\nBEGIN",
        "FUNCTION_BLOCK FB233\nVAR\n  c :  INT; // the count\nEND_VAR\nBEGIN",
    );
    let new = base.replace(
        "FUNCTION_BLOCK FB233\nVAR\n  c :  INT; // the count\n",
        "FUNCTION_BLOCK FB233\nVAR\n  c : INT; // the number of turns\n",
    );
    let (_t, sync, project, mut s7) = iface_batch(
        "iface-comment",
        &base,
        &["FC233", "FB233", "FC240", "FC270"],
        &[],
    );
    edit(&sync, SRC, &new);
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    let note = r.items[0].note.clone();
    assert!(
        !note.contains("interface changed"),
        "a comment is no interface change: {note}"
    );
    // FB233 compiled for its own text, its caller and instance DB not for it
    assert_eq!(s7.compiles, ["s7sync_batch002"]);
    assert_eq!(s7.block_seq["FB233"], 2);
    assert_eq!((s7.block_seq["FC240"], s7.block_seq["DB233"]), (1, 1));
}

#[test]
fn a_new_block_counts_as_no_interface_change() {
    let base = iface_base(CALL_FB, false);
    let (_t, sync, project, mut s7) = iface_batch(
        "iface-new",
        &base,
        &["FC233", "FB233", "FC240", "FC270"],
        &[],
    );
    let new = base.replace(
        "{ S7_language := 'v' }\nFUNCTION FC270",
        "{ S7_language := 'x' }\nFUNCTION FC280 : VOID\nBEGIN\nEND_FUNCTION\n\n{ S7_language := 'v' }\nFUNCTION FC270",
    );
    edit(&sync, SRC, &new);
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    let note = r.items[0].note.clone();
    assert!(
        !note.contains("interface changed"),
        "a new block names no caller: {note}"
    );
    assert!(
        note.contains("batch002: FC280 compiled (1 of 6 blocks changed)"),
        "{note}"
    );
    assert_eq!(s7.block_seq["FC280"], 1);
}

#[test]
fn a_rollback_puts_the_added_callers_back() {
    let base = iface_base(CALL_FB, false);
    let new = iface_new(&base);
    let (_t, _sync, _project, mut s7) = iface_batch(
        "iface-back",
        &base,
        &["FC233", "FB233", "FC240", "FC270"],
        &[],
    );
    // the plan of the write that would fail: FB233 changed and, for its interface, the caller
    // and the instance DB
    let plan = crate::ops::partial::plan(&new, Some(&base), Some(&base), &BTreeMap::new())
        .expect("a plan for the changed FB");
    assert_eq!(plan.blocks(), vec!["FB233", "FC240", "DB233"]);
    let dir = _sync.scratch("import");
    std::fs::create_dir_all(&dir).unwrap();
    let log = _sync.scratch("import-log");
    std::fs::create_dir_all(&log).unwrap();
    let target = crate::ops::partial::Target {
        program: &program(),
        name: "batch002",
        full: &dir.join("batch002.scl"),
        dir: &dir,
        ext: "scl",
        log: &log,
    };
    let note = crate::ops::partial::rollback(&mut s7, &target, &plan, &plan.blocks(), None);
    assert!(
        note.contains("the compiled blocks were put back as the last sync had them"),
        "{note}"
    );
    // changed block, caller and instance DB of the compile: all three of the base's texts
    assert_eq!(s7.compiles, ["s7sync_batch002"]);
    assert_eq!(
        (
            s7.block_seq["FB233"],
            s7.block_seq["FC240"],
            s7.block_seq["DB233"]
        ),
        (2, 2, 2)
    );
    assert_eq!((s7.block_seq["FC233"], s7.block_seq["FC270"]), (1, 1));
    no_temp(&s7);
}

/// `batch002` without its DB, with the pieces of `batch004` and `db001` along.
/// `batch002` without its DB, `batch004` with FC300 and `extra` behind it, `db001` with the
/// instance DB: the pieces that name FB233 live outside the item's own source.
fn others_setup(tag: &str, extra: &str) -> (Tmp, SyncDir, ProjectRef, Fake, String) {
    let base = no_db(&iface_base(CALL_FB, false));
    let (t, sync, project, s7) = iface_batch(
        tag,
        &base,
        &["FC233", "FB233", "FC240", "FC300", "FC310", "FC270"],
        &[
            ("batch004", &format!("{OTHERS_BASE}{extra}")),
            ("db001", DB001),
        ],
    );
    (t, sync, project, s7, base)
}

/// The base without the DB's part, which db001 holds in a source of its own here.
fn no_db(base: &str) -> String {
    base.replace(DB_OF_BATCH, "")
}

/// The batch004 file of the view.
const OTHER_SRC: &str = "view/S7_Program/Sources/batch004.scl";
/// batch004: FC300 and, after `extra`, FC310 that calls FB233.
const OTHERS_BASE: &str = "{ S7_language := 'x' }\nFUNCTION FC300 : VOID\nBEGIN\nEND_FUNCTION\n\n";
/// batch004's second part: FC310 calls FB233 by number.
const FC310: &str =
    "{ S7_language := 'z' }\nFUNCTION FC310 : VOID\nBEGIN\n  FB233;\nEND_FUNCTION\n";
const DB001: &str = "{ S7_language := 'w' }\nDATA_BLOCK DB 233\n FB 233\nBEGIN\nEND_DATA_BLOCK\n";
/// The DB's part as `iface_base` builds it into the item's own source.
const DB_OF_BATCH: &str =
    "{ S7_language := 'w' }\nDATA_BLOCK DB 233\n FB 233\nBEGIN\nEND_DATA_BLOCK\n\n";

#[test]
fn a_caller_in_another_source_compiles_with_the_interface_change() {
    let (_t, sync, project, mut s7, ref base) = others_setup("iface2", FC310);
    edit(&sync, SRC, &iface_new(base));
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "verified")]);
    let note = r.items[0].note.clone();
    assert!(
        note.contains(
            "batch002: FB233 compiled (1 of 4 blocks changed); interface changed, compiled with it: FC240; in other sources: FC310 (batch004), DB233 (db001)",
        ),
        "{note}"
    );
    // one compile per other source, after the item's own
    assert_eq!(
        s7.compiles,
        ["s7sync_batch002", "s7sync_batch004", "s7sync_db001"]
    );
    assert_eq!((s7.block_seq["FC310"], s7.block_seq["DB233"]), (2, 2));
    assert_eq!(
        s7.sources.keys().collect::<Vec<_>>(),
        ["batch002", "batch004", "db001"]
    );
    // the next run finds nothing to do
    assert!(run(&sync, &project, &mut s7).items.is_empty());
}

#[test]
fn a_pending_other_source_is_said_and_not_compiled() {
    // the item's own interface change, and batch004 changed on its own account: FC300's body
    // has a comment the base does not have
    let (_t, sync, project, mut s7, ref base) = others_setup("iface2-pending", FC310);
    edit(&sync, SRC, &iface_new(base));
    let disk4 = disk(&sync, OTHER_SRC).replace("\r\n", "\n");
    edit(
        &sync,
        OTHER_SRC,
        &disk4.replace(
            "FUNCTION FC300 : VOID\nBEGIN\n",
            "FUNCTION FC300 : VOID\nBEGIN\n// a note of FC300\n",
        ),
    );
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    assert_eq!(
        outcomes(&r),
        vec![
            o("Sources/batch002", "verified"),
            o("Sources/batch004", "verified"),
        ]
    );
    let note = r.items[0].note.clone();
    assert!(
        note.contains("; callers in other sources not compiled: FC310 (batch004, changed on disk)"),
        "{note}"
    );
    assert!(!note.contains("in other sources: FC310"), "{note}");
    // FC300 compiled by its own write, FC310 not for the interface change
    assert_eq!((s7.block_seq["FC300"], s7.block_seq["FC310"]), (2, 1));
}

#[test]
fn a_failing_caller_rolls_the_item_back() {
    let (_t, sync, project, mut s7, ref base) = others_setup("iface2-fail", FC310);
    s7.fail_compile_once.push("s7sync_batch004".into());
    edit(&sync, SRC, &iface_new(base));
    let r = run(&sync, &project, &mut s7);
    assert!(!r.ok);
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "not-written")]);
    let note = r.items[0].note.clone();
    assert!(
        note.contains(
            "FC310 (batch004) does not compile against the new interface of FB233: s7sync_batch004 compile error",
        ),
        "{note}"
    );
    assert!(note.contains("the compiled blocks were put back"));
    assert!(
        note.contains("; the callers of batch004 were compiled again as they had been"),
        "{note}"
    );
    assert!(
        r.items[0]
            .errors
            .iter()
            .any(|e| e.message.contains("Unknown keyword")),
        "{:?}",
        r.items[0].errors
    );
    // the item's own compile, the failed caller, the rollback, the callers again
    assert_eq!(
        s7.compiles,
        [
            "s7sync_batch002",
            "s7sync_batch004",
            "s7sync_batch002",
            "s7sync_batch004"
        ]
    );
    assert_eq!(
        (
            s7.block_seq["FB233"],
            s7.block_seq["FC240"],
            s7.block_seq["FC310"],
            s7.block_seq["FC300"],
            s7.block_seq["DB233"]
        ),
        (3, 3, 2, 1, 1)
    );
    assert_eq!(s7.sources["batch002"].text, *base);
    assert_eq!(
        s7.sources.keys().collect::<Vec<_>>(),
        ["batch002", "batch004", "db001"]
    );
}

#[test]
fn no_interface_change_touches_no_other_source() {
    let (_t, sync, project, mut s7, ref base) = others_setup("iface2-quiet", FC310);
    let new = base.replace(
        "FUNCTION FC233 : VOID\nBEGIN\n",
        "FUNCTION FC233 : VOID\nBEGIN\n// a note\n",
    );
    edit(&sync, SRC, &new);
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    let note = r.items[0].note.clone();
    assert!(!note.contains("interface changed"), "{note}");
    assert_eq!(s7.compiles, ["s7sync_batch002"]);
    assert_eq!((s7.block_seq["FC310"], s7.block_seq["DB233"]), (1, 1));
}

#[test]
fn a_caller_pending_in_step7_is_said() {
    let (_t, sync, project, mut s7, base) = others_setup("iface2-s7", FC310);
    let step7 = format!("{OTHERS_BASE}{FC310}").replace(
        "FUNCTION FC310 : VOID\nBEGIN\n",
        "FUNCTION FC310 : VOID\nBEGIN\n// a note only STEP 7 has\n",
    );
    s7.add_source("batch004", SourceKind::Scl, &step7);
    edit(&sync, SRC, &iface_new(&base));
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    let note = r.items[0].note.clone();
    assert!(
        note.contains(
            "; callers in other sources not compiled: FC310 (batch004, changed in STEP 7)",
        ),
        "{note}"
    );
    assert_eq!(s7.block_seq["FC310"], 1);
}

/// A block without a source that names the changed FB stands, the note names it.
#[test]
fn a_block_without_source_is_said() {
    let (_t, sync, project, mut s7, ref base) = others_setup("iface2-block", FC310);
    // a block of the folder without a source: a Blocks/ file of the view
    s7.add_block("FC400", "FUNCTION FC400\nBEGIN\n  FB233;\nEND_FUNCTION\n");
    let r0 = export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    assert!(r0.ok, "{r0:?}");
    edit(&sync, SRC, &iface_new(base));
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    let note = r.items[0].note.clone();
    assert!(
        note.contains("; blocks without source not compiled: FC400"),
        "{note}"
    );
    assert_eq!(s7.block_seq["FC400"], 1);
}

/// FB233 alone in its source: no plan, the source is written whole.
const ALONE: &str = "{ S7_language := 'y' }\nFUNCTION_BLOCK FB233\nBEGIN\nEND_FUNCTION_BLOCK\n";

/// [`others_setup`] with the item's source holding FB233 alone.
fn alone_setup(tag: &str) -> (Tmp, SyncDir, ProjectRef, Fake) {
    iface_batch(
        tag,
        ALONE,
        &["FB233", "FC300", "FC310"],
        &[
            ("batch004", &format!("{OTHERS_BASE}{FC310}")),
            ("db001", DB001),
        ],
    )
}

#[test]
fn a_source_written_whole_compiles_its_callers_in_other_sources() {
    let (_t, sync, project, mut s7) = alone_setup("iface3");
    edit(&sync, SRC, &iface_new(ALONE));
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "verified")]);
    let note = r.items[0].note.clone();
    assert!(
        note.contains("; in other sources: FC310 (batch004), DB233 (db001)"),
        "{note}"
    );
    assert_eq!(s7.source_writes, ["batch002"]);
    assert_eq!(s7.compiles, ["s7sync_batch004", "s7sync_db001"]);
    assert_eq!((s7.block_seq["FC310"], s7.block_seq["DB233"]), (2, 2));
    assert_eq!(
        s7.sources.keys().collect::<Vec<_>>(),
        ["batch002", "batch004", "db001"]
    );
}

#[test]
fn a_failing_caller_restores_a_source_written_whole() {
    let (_t, sync, project, mut s7) = alone_setup("iface3-fail");
    s7.fail_compile_once.push("s7sync_batch004".into());
    edit(&sync, SRC, &iface_new(ALONE));
    let r = run(&sync, &project, &mut s7);
    assert!(!r.ok);
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "not-written")]);
    let note = r.items[0].note.clone();
    assert!(
        note.contains("FC310 (batch004) does not compile against the new interface of FB233"),
        "{note}"
    );
    assert!(
        note.contains("; previous source restored in STEP 7"),
        "{note}"
    );
    assert!(
        note.contains("; the callers of batch004 were compiled again as they had been"),
        "{note}"
    );
    // the write, the failed caller, the restore, the caller again
    assert_eq!(s7.source_writes, ["batch002", "batch002"]);
    assert_eq!(s7.compiles, ["s7sync_batch004", "s7sync_batch004"]);
    assert_eq!(s7.sources["batch002"].text, ALONE);
    assert_eq!(s7.block_seq["DB233"], 1);
}

#[test]
fn without_the_rust_helper_the_callers_are_said() {
    let (_t, sync, project, mut s7) = alone_setup("iface3-c");
    s7.add_refused = true;
    edit(&sync, SRC, &iface_new(ALONE));
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    let note = r.items[0].note.clone();
    assert!(
        note.contains(
            "; callers in other sources not compiled: FC310 (batch004, needs helper = rust), DB233 (db001, needs helper = rust)"
        ),
        "{note}"
    );
    assert!(s7.compiles.is_empty(), "{:?}", s7.compiles);
}

#[test]
fn a_source_written_whole_without_interface_change_touches_no_other_source() {
    let (_t, sync, project, mut s7) = alone_setup("iface3-quiet");
    edit(
        &sync,
        SRC,
        &ALONE.replace("FB233\nBEGIN\n", "FB233\nBEGIN\n// a note\n"),
    );
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    assert!(
        !r.items[0].note.contains("other sources"),
        "{}",
        r.items[0].note
    );
    assert!(s7.compiles.is_empty(), "{:?}", s7.compiles);
}

/// `sync` linked to a fake `sclbench` in `t/tools`, for the `.sclb`'s generate-first and stamps.
#[cfg(unix)]
fn with_sclb(t: &Tmp, sync: SyncDir) -> (SyncDir, PathBuf) {
    let (sclb, build, tools) = super::sclb::sclb_files(t);
    (super::sclb::link(&sync, &sclb, &build, &tools, true), tools)
}

/// A caller whose `Compile()` answers Ok but leaves errors in its pane and rewrites no block:
/// the item is put back and the report says it did not compile, with no "in other sources".
#[test]
fn a_caller_that_does_not_update_is_not_said_compiled() {
    let (_t, sync, project, mut s7, ref base) = others_setup("caller-lies", FC310);
    s7.compile_lies_once.push("s7sync_batch004".into());
    s7.compile_output = Some(
        "Translate: plant\\S7 Program\\Sources Files\\s7sync_batch004\nE: L 00025 S 00008: Function not defined.\nResult: 1 Error(s), 0 Warning(s)\n"
            .into(),
    );
    edit(&sync, SRC, &iface_new(base));
    let r = run(&sync, &project, &mut s7);
    assert!(!r.ok);
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "not-written")]);
    let note = r.items[0].note.clone();
    assert!(
        note.contains(
            "FC310 (batch004) does not compile against the new interface of FB233: compile reported errors"
        ),
        "{note}"
    );
    assert!(!note.contains("in other sources"), "{note}");
    assert!(
        r.items[0]
            .errors
            .iter()
            .any(|e| e.message.contains("Function not defined")),
        "{:?}",
        r.items[0].errors
    );
    // the lying compile moved nothing; the rollback's undo compiled the caller again
    assert_eq!(s7.block_seq["FC310"], 2);
    let out = sync
        .scratch("import-log")
        .join(crate::step7::COMPILE_OUTPUT_FILE);
    assert!(
        std::fs::read_to_string(out)
            .unwrap()
            .contains("Function not defined"),
        "the compile output of the failed caller stays in import-log"
    );
}

/// The same without a pane: the unchanged signature itself is honest "not compiled".
#[test]
fn a_caller_that_did_not_move_is_not_said_compiled() {
    let (_t, sync, project, mut s7, ref base) = others_setup("caller-unmoved", FC310);
    s7.compile_lies_once.push("s7sync_batch004".into());
    edit(&sync, SRC, &iface_new(base));
    let r = run(&sync, &project, &mut s7);
    assert!(!r.ok);
    let note = r.items[0].note.clone();
    assert!(
        note.contains("block(s) FC310 did not update after compile"),
        "{note}"
    );
    assert!(!note.contains("in other sources"), "{note}");
    assert!(
        r.items[0]
            .errors
            .iter()
            .any(|e| e.message.contains("did not update")),
        "{:?}",
        r.items[0].errors
    );
    // the lying compile moved nothing; the rollback's undo compiled the caller again
    assert_eq!(s7.block_seq["FC310"], 2);
}

/// A caller naming a declaration-less block: `edit --check` says FC12 is generated first, it is
/// compiled from STEP 7's source before the caller, and the original goes back after.
#[cfg(unix)]
#[test]
fn a_caller_naming_a_declaration_less_block_gets_it_generated_first() {
    let base = no_db(&iface_base(CALL_FB, false));
    let caller = "{ S7_language := 'z' }\nFUNCTION FC310 : VOID\nBEGIN\n  // NEEDS FC12\n  FB233;\nEND_FUNCTION\n";
    let (t, sync, project, mut s7) = iface_batch(
        "caller-first",
        &base,
        &["FC233", "FB233", "FC240", "FC300", "FC310", "FC270"],
        &[
            ("batch004", &format!("{OTHERS_BASE}{caller}")),
            ("db001", DB001),
        ],
    );
    let (sync, _tools) = with_sclb(&t, sync);
    s7.add_block("FC12", "FUNCTION FC 12 : VOID\nBEGIN\nEND_FUNCTION\n");
    s7.note_generate = true;
    edit(&sync, SRC, &iface_new(&base));
    let r = run(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    let note = r.items[0].note.clone();
    assert!(
        note.contains("; in other sources: FC310 (batch004), DB233 (db001)"),
        "{note}"
    );
    assert!(
        note.contains("FC12 generated first for callers and put back"),
        "{note}"
    );
    assert_eq!((s7.block_seq["FC310"], s7.block_seq["DB233"]), (2, 2));
    assert_eq!(s7.blocks["FC12"], "copied FC12\n");
    let seen = s7.seen.lock().unwrap().clone();
    let at = |what: &str| {
        seen.iter()
            .position(|l| l.starts_with(what))
            .unwrap_or_else(|| panic!("{what} not in {seen:?}"))
    };
    assert!(
        at("block FC12") < at("compile s7sync_batch004")
            && at("compile s7sync_batch004") < at("copy FC12 from plant-"),
        "{seen:?}"
    );
}

/// After a caller's failure and the rollback, `project stamps` names a conflict user: the
/// rollback compiles that block again from the source's last text, and the stamps say clean.
#[cfg(unix)]
#[test]
fn rollback_catches_up_a_conflict_user() {
    let (t, sync, project, mut s7, ref base) = others_setup("rollback-up", FC310);
    let (sync, tools) = with_sclb(&t, sync);
    std::fs::write(
        tools.join("stamps.seq"),
        "{\"conflicts\":[{\"user\":\"FC240\"}],\"open\":[\"FC240\"]}\n{\"conflicts\":[],\"open\":[]}\n",
    )
    .unwrap();
    s7.fail_compile_once.push("s7sync_batch004".into());
    edit(&sync, SRC, &iface_new(base));
    let r = run(&sync, &project, &mut s7);
    assert!(!r.ok);
    let note = r.items[0].note.clone();
    assert!(note.contains("; time stamps: no conflict"), "{note}");
    let batch_compiles = s7
        .compiles
        .iter()
        .filter(|c| *c == "s7sync_batch002")
        .count();
    assert_eq!(
        batch_compiles, 3,
        "item, rollback, catch-up: {:?}",
        s7.compiles
    );
}

/// The editor did not start for the catch-up compile (a leftover window): the rollback tries it
/// again with the editors stopped and the conflict clears.
#[cfg(unix)]
#[test]
fn rollback_retries_a_caller_after_the_editor_did_not_start() {
    let (t, sync, project, mut s7, ref base) = others_setup("rollback-start", FC310);
    let (sync, tools) = with_sclb(&t, sync);
    std::fs::write(
        tools.join("stamps.seq"),
        "{\"conflicts\":[{\"user\":\"FC240\"}],\"open\":[\"FC240\"]}\n{\"conflicts\":[],\"open\":[]}\n",
    )
    .unwrap();
    s7.fail_compile_once.push("s7sync_batch004".into());
    // 1 item's own, 2 failed caller, 3 rollback, 4 caller again, 5 catch-up: start fails
    s7.start_fail_at.push(5);
    edit(&sync, SRC, &iface_new(base));
    let r = run(&sync, &project, &mut s7);
    assert!(!r.ok);
    let note = r.items[0].note.clone();
    assert!(note.contains("; time stamps: no conflict"), "{note}");
    let batch_compiles = s7
        .compiles
        .iter()
        .filter(|c| *c == "s7sync_batch002")
        .count();
    assert_eq!(batch_compiles, 4, "{:?}", s7.compiles);
}

/// A conflict user that does not compile (or has no source) is named in the report as open
/// and save after the rollback could not clear it.
#[cfg(unix)]
#[test]
fn rollback_names_the_blocks_to_open_and_save() {
    let base = iface_base(CALL_FB, false).replace(
        "FUNCTION FC270 : VOID\nBEGIN\nEND_FUNCTION\n",
        "FUNCTION FC270 : VOID\nBEGIN\nNOT_COMPILED\nEND_FUNCTION\n",
    );
    let (t, sync, project, mut s7) = iface_batch(
        "rollback-open",
        &base,
        &["FC233", "FB233", "FC240", "FC300", "FC310", "FC270"],
        &[
            ("batch004", &format!("{OTHERS_BASE}{FC310}")),
            ("db001", DB001),
        ],
    );
    let (sync, tools) = with_sclb(&t, sync);
    std::fs::write(
        tools.join("stamps.seq"),
        "{\"conflicts\":[{\"user\":\"FC270\"}],\"open\":[\"FC270\"]}\n",
    )
    .unwrap();
    s7.fail_compile_once.push("s7sync_batch004".into());
    edit(&sync, SRC, &iface_new(&no_db(&base)));
    let r = run(&sync, &project, &mut s7);
    assert!(!r.ok);
    let note = r.items[0].note.clone();
    assert!(
        note.contains("; time stamps: 1 conflicts, open and save: FC270"),
        "{note}"
    );
}
