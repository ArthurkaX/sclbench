//! The writes: a block or a source compiled from a file (`s7write32.exe`'s modes), symbols
//! imported, blocks copied, and the batch steps of `ops::import_build` (sources added, compiled one
//! by one, blocks removed and generated). Never UnattendedServerMode: a dialog STEP 7 raises is the
//! user's to see, and the daemon's limit on the call ends a wait for it.

use super::com::{Disp, Variant, clsid, guid_text, wide};
use super::editors::{self, ansi};
use super::project::{Log, Session, blocks_folder, by_name, generate, sources_folder};
use super::win::{self, pump};
use s7com::protocol::{
    BlockInfo, Compiled, Done, Editor, GeneratedBlock, NewSource, Outcome, Phase, Program,
    Progress, SourceCompiled, SymbolMode, SymbolsImported,
};
use s7com::rules::{
    UniqueProgram, ambiguous_program_error, import_summary, is_copied_block, is_standard_library,
    is_temp_source, protected, select_by_location, source_type, temp_source, unique_program,
};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::time::{Duration, SystemTime};
use windows_sys::Win32::System::Registry::{HKEY_CLASSES_ROOT, RRF_RT_REG_SZ, RegGetValueW};

/// STEP 7's type code of a source added from a file: it takes the kind from the file's extension.
const SOURCE_FROM_FILE: i32 = 65;

fn sources_of(pr: &Disp, program: &Program) -> Result<Disp, String> {
    sources_folder(pr).ok_or_else(|| format!("program {} has no Sources folder", program.name))
}

fn blocks_of(pr: &Disp, program: &Program) -> Result<Disp, String> {
    blocks_folder(pr).ok_or_else(|| format!("{} has no Blocks folder", program.name))
}

/// Every member of `folder` indexed once by `Name` for batch removals.
fn index_named(folder: &Disp) -> HashMap<String, Vec<Disp>> {
    let mut map: HashMap<String, Vec<Disp>> = HashMap::new();
    for x in folder.members("Next") {
        map.entry(x.text("Name")).or_default().push(x);
    }
    map
}

/// Removes every member recorded for `name` in `index`, returning whether any was there.
fn drop_indexed(
    index: &mut HashMap<String, Vec<Disp>>,
    name: &str,
    log: &Log,
) -> Result<bool, String> {
    let Some(items) = index.get(name) else {
        return Ok(false);
    };
    for x in items {
        match x.call("Remove", Vec::new()) {
            Ok(_) => log.say(&format!("removed {name}")),
            Err(e) => {
                log.say(&format!("{name} not removed: {e}"));
                return Err(e.0);
            }
        }
    }
    let found = !items.is_empty();
    index.remove(name);
    Ok(found)
}

/// Every member named `name` removed from `folder`: whether one was there, or why one stays (open
/// in an editor: "being processed by another application"). STEP 7's names are not case
/// sensitive: `DB130` and `db130` are one source.
pub(super) fn drop_named(folder: &Disp, name: &str, log: &Log) -> Result<bool, String> {
    let mut found = false;
    for x in folder.members("Next") {
        if !s7com::rules::same_name(&x.text("Name"), name) {
            continue;
        }
        found = true;
        match x.call("Remove", Vec::new()) {
            Ok(_) => log.say(&format!("removed {name}")),
            Err(e) => {
                log.say(&format!("{name} not removed: {e}"));
                return Err(e.0);
            }
        }
    }
    Ok(found)
}

fn add_source(src: &Disp, name: &str, file: &str) -> Result<Disp, String> {
    let list = src.object("Next").map_err(String::from)?;
    let args = vec![
        Variant::text(name),
        Variant::int(SOURCE_FROM_FILE),
        Variant::text(file),
    ];
    list.call("Add", args)
        .map_err(String::from)?
        .into_object()
        .ok_or_else(|| "Sources.Add gave no source".to_string())
}

/// A source's compile with what goes with it: the editor's processes taken before, the error pane
/// of the window holding the source read after, that window and an editor the compile started
/// closed. `Err`: STEP 7's words, as `compile error: ...`.
fn compile(
    source: &Disp,
    name: &str,
    editor: Editor,
    log: &Log,
    tracked: &mut BTreeSet<u32>,
) -> CompileRun {
    let mut states = editors::processes(editor);
    let seen: BTreeSet<u32> = states.iter().map(|(p, _)| p.pid).collect();
    editors::track(&seen, tracked, &states);
    let running: Vec<s7com::rules::EditorProcess> = states.iter().map(|(p, _)| *p).collect();
    let wanted = s7com::rules::editors_to_wait(tracked, &running);
    if !states.is_empty() {
        editors::log_processes(editor, "before compile", &states, log);
    }
    if !wanted.is_empty() {
        editors::wait_gone(
            editor,
            &wanted,
            Duration::from_secs(30),
            "before Compile",
            log,
        );
        states = editors::processes(editor);
        let now: BTreeSet<u32> = states.iter().map(|(p, _)| p.pid).collect();
        editors::track(&now, tracked, &states);
    }
    let before: BTreeSet<u32> = states.iter().map(|(p, _)| p.pid).collect();
    let call = || {
        (source.call("Compile", Vec::new()))
            .map(|_| ())
            .map_err(|e| format!("compile error: {e}"))
    };
    let mut status = call();
    // the editor did not start (a VM write of a patch: the SCL editor of the source before
    // closed in the same second, the next Compile() waited 2 min and failed with E_FAIL): once
    // more after the editor processes seen now have gone (bounded, never ended by us)
    if let Err(e) = &status
        && s7com::rules::editor_did_not_start(e)
    {
        log.say(&format!(
            "{e}; once more after waiting up to 30 s for the editor"
        ));
        let states = editors::processes(editor);
        editors::track(&before, tracked, &states);
        editors::log_processes(editor, "after editor did not start", &states, log);
        let pids: Vec<u32> = states.iter().map(|(p, _)| p.pid).collect();
        if pids.is_empty() {
            log.say("no editor process to wait for; 5 s before the retry");
            pump(Duration::from_secs(5));
        } else {
            editors::wait_gone(editor, &pids, Duration::from_secs(30), "before retry", log);
        }
        status = call();
    }
    log.say(match &status {
        Ok(()) => "compiled",
        Err(e) => e,
    });
    let pane = editors::compile_pane(editor, name, log);
    editors::close_leftover(editor, name, &before, log);
    let states = editors::processes(editor);
    editors::track(&before, tracked, &states);
    CompileRun { done: status, pane }
}

/// A compile and the error pane it left, or why that pane could not be read.
struct CompileRun {
    done: Result<(), String>,
    pane: Result<String, String>,
}

fn write_pane(out: &str, pane: &Result<String, String>) {
    let (file, text) = match pane {
        Ok(text) => ("compile-output.txt", text),
        Err(why) => ("compile-output-error.txt", why),
    };
    let _ = std::fs::write(Path::new(out).join(file), text);
}

/// A file STEP 7 wrote, in its ANSI code page, as text.
fn read_ansi(file: &str) -> Option<String> {
    std::fs::read(file).ok().map(|b| ansi(&b))
}

/// Refuses a block STEP 7 gives no text of (open in an editor: its source would fail at once) or
/// whose text says it is a library or know-how protected block.
fn precheck(blocks: &Disp, block: &str, out: &str, log: &Log) -> Result<(), String> {
    let Some(x) = by_name(blocks).remove(block) else {
        log.say(&format!("precheck: {block} is new"));
        return Ok(());
    };
    let probe = format!("{out}\\precheck-{block}.awl");
    if let Err(e) = generate(&x, &probe) {
        log.say(&format!("precheck: {e}; once more after 5 s"));
        pump(Duration::from_secs(5));
        generate(&x, &probe).map_err(|e| {
            format!(
                "{block} not written: STEP 7 gives no source of it ({e}): is it open in an editor?"
            )
        })?;
    }
    let text = read_ansi(&probe).unwrap_or_default();
    let _ = std::fs::remove_file(&probe);
    if let Some(why) = protected(&text) {
        return Err(format!("{block} not written: {why}"));
    }
    log.say(&format!("precheck: {block} gives its source"));
    Ok(())
}

/// A command's folder made and its compile output of an earlier command gone.
fn begin(s: &mut Session, out: &str) -> Result<(), String> {
    s.log.set_folder(out)?;
    let _ = std::fs::remove_file(Path::new(out).join("compile-output.txt"));
    let _ = std::fs::remove_file(Path::new(out).join("compile-output-error.txt"));
    Ok(())
}

pub fn write_block(
    s: &mut Session,
    program: &Program,
    block: &str,
    file: &str,
    out: &str,
    check: bool,
) -> Result<String, String> {
    begin(s, out)?;
    let source = temp_source(block);
    s.log
        .say(&format!("write {block} of {} from {file}", program.name));
    let pr = s.program(program)?;
    let src = sources_of(&pr, program)?;
    if check && let Some(blocks) = blocks_folder(&pr) {
        precheck(&blocks, block, out, &s.log)?;
    }
    // an s7sync_ source left by an earlier write that failed: it goes if it can
    let _ = drop_named(&src, &source, &s.log);
    let added =
        add_source(&src, &source, file).map_err(|e| format!("{block}: source not added: {e}"))?;
    let run = compile(
        &added,
        &source,
        Editor::for_file(file),
        &s.log,
        &mut s.helper_editors,
    );
    drop(added);
    write_pane(out, &run.pane);
    if drop_named(&src, &source, &s.log).is_err() {
        return Err(format!(
            "{block}: STEP 7 kept the source {source} open after the compile (is the block open in an editor? see the editor's error list; close its windows, the source goes at the next write)"
        ));
    }
    run.done.map_err(|e| format!("{block} {e}"))?;
    Ok(format!("{block} compiled (to be verified)"))
}

pub fn write_source(
    s: &mut Session,
    program: &Program,
    name: &str,
    file: &str,
    out: &str,
) -> Result<String, String> {
    begin(s, out)?;
    s.log.say(&format!(
        "write source {name} of {} from {file}",
        program.name
    ));
    let pr = s.program(program)?;
    let src = sources_of(&pr, program)?;
    drop_named(&src, name, &s.log).map_err(|e| {
        format!("{name}: existing source could not be removed (is it open in an editor?): {e}")
    })?;
    let added =
        add_source(&src, name, file).map_err(|e| format!("{name}: source not added: {e}"))?;
    let run = compile(
        &added,
        name,
        Editor::for_file(file),
        &s.log,
        &mut s.helper_editors,
    );
    write_pane(out, &run.pane);
    run.done.map_err(|e| format!("{name} {e}"))?;
    Ok(format!("{name} compiled (to be verified)"))
}

/// Members of a folder removed by name, each with its outcome.
fn remove_each(
    folder: &Disp,
    names: &[String],
    log: &Log,
    what: &str,
    progress: &mut dyn FnMut(Progress),
) -> Vec<Outcome> {
    if names.is_empty() {
        return Vec::new();
    }
    let mut index = index_named(folder);
    let mut out = Vec::with_capacity(names.len());
    for (i, n) in names.iter().enumerate() {
        let done = match drop_indexed(&mut index, n, log) {
            Ok(true) => Done::Ok(format!("{n} removed")),
            Ok(false) => Done::Ok(format!("{n} absent")),
            Err(e) => Done::Error(format!(
                "{n}: {what} not removed (is it open in an editor?): {e}"
            )),
        };
        out.push(Outcome {
            name: n.clone(),
            done,
        });
        progress(Progress {
            phase: Phase::Remove,
            done: i + 1,
            total: names.len(),
            item: Some(n.clone()),
        });
    }
    out
}

pub fn remove_sources(
    s: &mut Session,
    program: &Program,
    names: &[String],
    progress: &mut dyn FnMut(Progress),
) -> Result<Vec<Outcome>, String> {
    let src = sources_of(&s.program(program)?, program)?;
    Ok(remove_each(&src, names, &s.log, "source", progress))
}

pub fn remove_blocks(
    s: &mut Session,
    program: &Program,
    names: &[String],
    progress: &mut dyn FnMut(Progress),
) -> Result<Vec<Outcome>, String> {
    let blocks = blocks_of(&s.program(program)?, program)?;
    Ok(remove_each(&blocks, names, &s.log, "block", progress))
}

pub fn add_sources(
    s: &mut Session,
    program: &Program,
    sources: &[NewSource],
) -> Result<Vec<Outcome>, String> {
    let src = sources_of(&s.program(program)?, program)?;
    Ok(sources
        .iter()
        .map(|n| {
            let added = drop_named(&src, &n.name, &s.log)
                .map_err(|e| {
                    format!(
                        "{}: existing source could not be removed (is it open in an editor?): {e}",
                        n.name
                    )
                })
                .and_then(|_| {
                    add_source(&src, &n.name, &n.file)
                        .map_err(|e| format!("{}: source not added: {e}", n.name))
                });
            let done = match added {
                Ok(_) => Done::Ok(format!("{} added", n.name)),
                Err(e) => Done::Error(e),
            };
            Outcome {
                name: n.name.clone(),
                done,
            }
        })
        .collect())
}

/// The editor `Compile()` opens for a source of the folder: by its type, else its file.
fn editor_of(source: &Disp) -> Editor {
    let t = source_type(source.int("ConcreteType"), false, &source.text("FilePath"));
    if t.ext == Some("scl") {
        Editor::Scl
    } else {
        Editor::Stl
    }
}

pub fn compile_sources(
    s: &mut Session,
    program: &Program,
    names: &[String],
    out: &str,
    progress: &mut dyn FnMut(Progress),
) -> Result<Compiled, String> {
    begin(s, out)?;
    let pr = s.program(program)?;
    let src = sources_of(&pr, program)?;
    let mut all = by_name(&src);
    let mut c = Compiled::default();
    for (k, name) in names.iter().enumerate() {
        let source = match all.remove(name) {
            None => SourceCompiled {
                name: name.clone(),
                done: Done::Error(format!("{name} is not in the Sources folder")),
                pane: None,
                pane_error: Some(format!("{name} is not in the Sources folder")),
            },
            Some(x) => {
                s.log.say(&format!("compile {name}"));
                let run = compile(&x, name, editor_of(&x), &s.log, &mut s.helper_editors);
                let (pane, pane_error) = match run.pane {
                    Ok(text) => (Some(text), None),
                    Err(why) => (None, Some(why)),
                };
                let done = match run.done {
                    Ok(()) => Done::Ok(format!("{name} compiled")),
                    Err(e) => Done::Error(format!("{name} {e}")),
                };
                SourceCompiled {
                    name: name.clone(),
                    done,
                    pane,
                    pane_error,
                }
            }
        };
        c.sources.push(source);
        progress(Progress {
            phase: Phase::Compile,
            done: k + 1,
            total: names.len(),
            item: Some(name.clone()),
        });
    }
    c.blocks = blocks_folder(&pr)
        .map(|b| b.members("Next").iter().map(|x| x.text("Name")).collect())
        .unwrap_or_default();
    Ok(c)
}

pub fn generate_blocks(
    s: &mut Session,
    program: &Program,
    blocks: &[String],
    out: &str,
    progress: &mut dyn FnMut(Progress),
) -> Result<Vec<GeneratedBlock>, String> {
    s.log.set_folder(out)?;
    let mut all = by_name(&blocks_of(&s.program(program)?, program)?);
    let mut done = Vec::new();
    for (k, name) in blocks.iter().enumerate() {
        let (result, know_how) = match all.remove(name) {
            None => (Done::Error(format!("{name} is not in the program")), None),
            Some(x) => {
                let file = format!("{out}\\{name}.awl");
                let r = match generate(&x, &file) {
                    Ok(()) => Done::Ok(file),
                    Err(e) => {
                        s.log.say(&format!("{name}: {e}"));
                        Done::Error(e)
                    }
                };
                (r, x.flag("KnowHowProtection"))
            }
        };
        done.push(GeneratedBlock {
            name: name.clone(),
            done: result,
            know_how,
        });
        progress(Progress {
            phase: Phase::Generate,
            done: k + 1,
            total: blocks.len(),
            item: Some(name.clone()),
        });
    }
    Ok(done)
}

/// Removes every source whose name starts with `s7sync_` from all programs: the temporary
/// sources a crashed write left behind.
pub fn clean_temp_sources(
    s: &mut Session,
    progress: &mut dyn FnMut(Progress),
) -> Result<Vec<Outcome>, String> {
    let programs: Vec<Program> = s
        .opened()?
        .programs
        .iter()
        .map(|(p, _, _)| p.clone())
        .collect();
    let mut out = Vec::new();
    for program in programs {
        let pr = s.program(&program)?;
        let Some(src) = sources_folder(&pr) else {
            continue;
        };
        let names: Vec<String> = src
            .members("Next")
            .iter()
            .map(|x| x.text("Name"))
            .filter(|n| is_temp_source(n))
            .collect();
        if names.is_empty() {
            continue;
        }
        out.extend(remove_each(&src, &names, &s.log, "source", progress));
    }
    Ok(out)
}

pub fn list_blocks(s: &mut Session, program: &Program) -> Result<Vec<String>, String> {
    let blocks = blocks_of(&s.program(program)?, program)?;
    Ok(blocks
        .members("Next")
        .iter()
        .map(|x| x.text("Name"))
        .collect())
}

pub fn block_info(
    s: &mut Session,
    program: &Program,
    wanted: Option<&[String]>,
) -> Result<Vec<BlockInfo>, String> {
    let blocks = blocks_of(&s.program(program)?, program)?;
    Ok(blocks
        .members("Next")
        .iter()
        .filter_map(|x| {
            let name = x.text("Name");
            if wanted.is_some_and(|w| !w.contains(&name)) {
                return None;
            }
            Some(BlockInfo {
                symbol: x.text("SymbolicName"),
                language: x.text("Language"),
                size: x.int("Size"),
                modified: x
                    .date("Modified")
                    .map(s7com::rules::date_bits)
                    .unwrap_or_default(),
                know_how: x.flag("KnowHowProtection"),
                name,
            })
        })
        .collect())
}

/// STEP 7's symbol import log, `S7Tmp\sym_imp.txt` beside its COM server: the server's
/// `InprocServer32` path, and each folder above it.
fn import_log() -> Option<String> {
    let cls = clsid("Simatic.Simatic").ok()?;
    let key = wide(&format!("CLSID\\{}\\InprocServer32", guid_text(&cls)));
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: the buffer's size in bytes given; REG_EXPAND_SZ comes back expanded
    let r = unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            key.as_ptr(),
            std::ptr::null(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if r != 0 {
        return None;
    }
    let dll = super::com::from_wide(&buf);
    Path::new(&dll)
        .ancestors()
        .skip(1)
        .map(|d| d.join("S7Tmp").join("sym_imp.txt"))
        .find(|p| p.is_file())
        .map(|p| p.display().to_string())
}

/// The import log copied as UTF-8 into `out\sym_imp.txt`; its counts line, or why there is none.
fn copy_import_log(log: Option<&str>, since: SystemTime, out: &str) -> String {
    let Some(log) = log else {
        return "import log not found".into();
    };
    let fresh = std::fs::metadata(log)
        .and_then(|m| m.modified())
        .is_ok_and(|t| t >= since);
    if !fresh {
        return "STEP 7 wrote no import log".into();
    }
    let Some(text) = read_ansi(log) else {
        return "import log not readable".into();
    };
    let _ = std::fs::write(Path::new(out).join("sym_imp.txt"), &text);
    import_summary(&text).unwrap_or_default()
}

pub fn import_symbols(
    s: &mut Session,
    program: &Program,
    file: &str,
    mode: SymbolMode,
    out: &str,
) -> Result<SymbolsImported, String> {
    s.log.set_folder(out)?;
    if !Path::new(file).is_file() {
        return Err(format!("{file}: no such file"));
    }
    let pr = s.program(program)?;
    let table = pr
        .object("SymbolTable")
        .map_err(|e| format!("the program has no symbol table: {e}"))?;
    let log = import_log();
    // the file system's times are coarser than the clock's: a second's slack
    let since = SystemTime::now() - Duration::from_secs(1);
    let notepads: std::collections::HashSet<u32> =
        win::pids_of("notepad.exe").into_iter().collect();
    let flag = mode.code();
    let r = table.call("Import", vec![Variant::text(file), Variant::int(flag)]);
    let returned = r.as_ref().ok().and_then(Variant::as_int).unwrap_or(-1);
    s.log
        .say(&format!("Import({file}, {flag}): returned {returned}"));
    // STEP 7 opens its log in Notepad after an import
    let closed = editors::close_new_notepads(&notepads);
    s.log.say(if closed > 0 {
        "closed the Notepad STEP 7 opened on its import log"
    } else {
        "no Notepad opened on the import log"
    });
    let summary = copy_import_log(log.as_deref(), since, out);
    match r {
        Err(e) => Err(format!("symbols not imported: {e} ({summary})")),
        Ok(_) => Ok(SymbolsImported {
            mode,
            returned,
            summary,
        }),
    }
}

/// Where `copy_blocks` takes blocks: each block by name, and the words for the report.
struct Origin {
    blocks: std::collections::HashMap<String, Disp>,
    whence: String,
}

/// Resolves `named` by `(station, cpu, name)` against `LogPath` in another project, without
/// writing or copying anything.
pub fn resolve_other(
    s: &mut Session,
    path: &str,
    named: &str,
    station: &str,
    cpu: &str,
) -> Result<Disp, String> {
    let programs = s.other_project(path)?.members("Programs");
    let entries: Vec<(String, String)> = programs
        .iter()
        .map(|p| (p.text("Name"), p.text("LogPath")))
        .collect();
    let idx = select_by_location(
        entries
            .iter()
            .map(|(name, lp)| (name.as_str(), lp.as_str())),
        path,
        named,
        station,
        cpu,
    )?;
    Ok(programs[idx].clone())
}

fn origin(
    s: &mut Session,
    program: &Program,
    from: Option<&str>,
    from_program: Option<&str>,
    from_station: Option<&str>,
    from_cpu: Option<&str>,
) -> Result<Origin, String> {
    let mut blocks = std::collections::HashMap::new();
    let mut take = |pr: &Disp| {
        if let Some(b) = blocks_folder(pr) {
            for (n, x) in by_name(&b) {
                blocks.entry(n).or_insert(x);
            }
        }
    };
    let Some(path) = from else {
        for p in s.all_projects()? {
            if is_standard_library(&p.text("LogPath")) {
                p.members("Programs").iter().for_each(&mut take);
            }
        }
        return Ok(Origin {
            blocks,
            whence: "the Standard Library".into(),
        });
    };
    let programs = s.other_project(path)?.members("Programs");
    let entries: Vec<(String, String, bool)> = programs
        .iter()
        .map(|p| {
            (
                p.text("Name"),
                p.text("LogPath"),
                blocks_folder(p).is_some(),
            )
        })
        .collect();
    let named = from_program.unwrap_or(&program.name);
    let picked = if let Some(cpu) = from_cpu.filter(|c| !c.is_empty()) {
        let idx = select_by_location(
            entries
                .iter()
                .map(|(name, lp, _)| (name.as_str(), lp.as_str())),
            path,
            named,
            from_station.unwrap_or_default(),
            cpu,
        )?;
        &programs[idx]
    } else {
        match unique_program(
            entries.iter().map(|(name, _, has)| (name.as_str(), *has)),
            named,
            false,
        ) {
            UniqueProgram::One(i) => &programs[i],
            UniqueProgram::Many(n) => return Err(ambiguous_program_error(path, named, n)),
            UniqueProgram::None if from_program.is_none() => {
                let with_blocks: Vec<&Disp> = programs
                    .iter()
                    .filter(|p| blocks_folder(p).is_some())
                    .collect();
                match with_blocks.as_slice() {
                    [only] => *only,
                    _ => return Err(format!("{path} has no S7 program {named}")),
                }
            }
            UniqueProgram::None => return Err(format!("{path} has no S7 program {named}")),
        }
    };
    take(picked);
    Ok(Origin {
        blocks,
        whence: path.to_string(),
    })
}

#[allow(clippy::too_many_arguments)]
pub fn copy_blocks(
    s: &mut Session,
    program: &Program,
    names: &[String],
    from: Option<&str>,
    from_program: Option<&str>,
    from_station: Option<&str>,
    from_cpu: Option<&str>,
    progress: &mut dyn FnMut(Progress),
) -> Result<Vec<Outcome>, String> {
    let dest = blocks_of(&s.program(program)?, program)?;
    let o = origin(s, program, from, from_program, from_station, from_cpu)?;
    let mut dest_index = if names.is_empty() {
        HashMap::new()
    } else {
        index_named(&dest)
    };
    let mut out = Vec::new();
    for (k, n) in names.iter().enumerate() {
        let done = match copy_one(&dest, &mut dest_index, &o, n, &s.log) {
            Ok(t) => Done::Ok(t),
            Err(e) => Done::Error(e),
        };
        out.push(Outcome {
            name: n.clone(),
            done,
        });
        progress(Progress {
            phase: Phase::Copy,
            done: k + 1,
            total: names.len(),
            item: Some(n.clone()),
        });
    }
    Ok(out)
}

/// One block copied over the target's of that name, which goes first (a copy over a block asks
/// in a dialog whether to overwrite it).
fn copy_one(
    dest: &Disp,
    dest_index: &mut HashMap<String, Vec<Disp>>,
    o: &Origin,
    n: &str,
    log: &Log,
) -> Result<String, String> {
    if !is_copied_block(n) {
        return Err(format!("{n} is no block name"));
    }
    let whence = &o.whence;
    let x = o
        .blocks
        .get(n)
        .ok_or_else(|| format!("{n} is not in {whence}"))?;
    let removed = drop_indexed(dest_index, n, log)
        .map_err(|e| format!("{n} not removed before the copy (open in an editor?): {e}"))?;
    x.call("Copy", vec![Variant::object(dest)]).map_err(|e| {
        let note = if removed {
            " (the project's own was removed)"
        } else {
            ""
        };
        format!("{n} not copied from {whence}{note}: {e}")
    })?;
    log.say(&format!("copied {n} from {whence}"));
    Ok(format!("{n} copied from {whence}"))
}
