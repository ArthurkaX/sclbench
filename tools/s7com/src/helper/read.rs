//! The reads of `s7read32.exe`: every block's and source's properties in one pass (`meta`), and the
//! texts of blocks (`GenerateSource`), sources (`Export`) and symbol tables (`SymbolTable.Export`).
//! Nothing is added to STEP 7's project list here.

use super::com::Disp;
use super::project::{Session, blocks_folder, export, generate, sources_folder};
use super::win::pump;
use s7com::protocol::{
    BlockMeta, Done, EditKind, GenBlock, GenSource, GenSymbols, Generated, Item, ItemKind, Meta,
    Phase, Program, Progress, SourceMeta,
};
use s7com::rules::{
    date_bits, infer_ext, is_block, is_other_source, is_temp_source, program_matches, source_type,
};
use std::time::Duration;

/// A source's extension and whether it is held encrypted, from its properties.
fn source_kind(x: &Disp, concrete: i64) -> (Option<&'static str>, bool) {
    let encrypted = x.int("IsEncrypted") == 1;
    let t = source_type(concrete, encrypted, &x.text("FilePath"));
    (t.ext, t.encrypted)
}

fn modified(x: &Disp) -> String {
    x.date("Modified").map(date_bits).unwrap_or_default()
}

/// The source names of a Sources folder s7daemon keeps: not empty, not its own temporary ones.
fn kept_source(name: &str) -> bool {
    !name.is_empty() && !is_temp_source(name)
}

pub fn meta(s: &mut Session) -> Result<Meta, String> {
    let p = s.opened()?;
    if p.programs.is_empty() {
        return Err(format!("project {} has no S7 program", p.name));
    }
    let mut m = Meta::default();
    for (i, (program, _, pr)) in p.programs.iter().enumerate() {
        m.programs.push(program.clone());
        match blocks_folder(pr) {
            None => s
                .log
                .say(&format!("program {}: no Blocks folder", program.name)),
            Some(b) => {
                for x in b.members("Next") {
                    let name = x.text("Name");
                    if !is_block(&name) {
                        continue;
                    }
                    m.blocks.push(BlockMeta {
                        program: i,
                        symbol: x.text("SymbolicName"),
                        language: x.text("Language"),
                        size: x.int("Size"),
                        modified: modified(&x),
                        name,
                    });
                }
            }
        }
        match sources_folder(pr) {
            None => s
                .log
                .say(&format!("program {}: no Sources folder", program.name)),
            Some(f) => {
                for x in f.members("Next") {
                    let name = x.text("Name");
                    if !kept_source(&name) {
                        continue;
                    }
                    let concrete = x.int("ConcreteType");
                    let (ext, _) = source_kind(&x, concrete);
                    if ext.is_none() && concrete != -1 {
                        continue;
                    }
                    m.sources.push(SourceMeta {
                        program: i,
                        name,
                        ext: ext.unwrap_or_default().into(),
                        concrete_type: concrete,
                        size: x.int("Size"),
                        modified: modified(&x),
                    });
                }
            }
        }
    }
    Ok(m)
}

/// What of one program `generate` exports.
struct Wanted<'a> {
    blocks: Vec<&'a str>,
    sources: Vec<&'a str>,
    symbols: bool,
    /// Nothing named: everything.
    all: bool,
}

fn wanted<'a>(only: Option<&'a [Item]>, program: &Program) -> Wanted<'a> {
    let Some(items) = only else {
        return Wanted {
            blocks: Vec::new(),
            sources: Vec::new(),
            symbols: true,
            all: true,
        };
    };
    let mine = |k: ItemKind| {
        items.iter().filter(move |w| {
            w.kind == k && program_matches(&w.program, &program.name, &program.parent)
        })
    };
    Wanted {
        blocks: mine(ItemKind::Block).map(|w| w.name.as_str()).collect(),
        sources: mine(ItemKind::Source).map(|w| w.name.as_str()).collect(),
        symbols: mine(ItemKind::Symbols).next().is_some(),
        all: false,
    }
}

/// A text asked for and not (yet) written: tried again once after the pass.
enum Retry {
    Block(usize, Disp, String),
    Source(usize, Disp, String),
}

/// The pass's count, sent as `progress` after each item.
struct Count<'p> {
    done: usize,
    total: usize,
    send: &'p mut dyn FnMut(Progress),
}

impl Count<'_> {
    fn one(&mut self, item: &str) {
        self.done += 1;
        (self.send)(Progress {
            phase: Phase::Generate,
            done: self.done,
            total: self.total.max(self.done),
            item: Some(item.to_string()),
        });
    }
}

pub fn generate_texts(
    s: &mut Session,
    only: Option<&[Item]>,
    out: &str,
    progress: &mut dyn FnMut(Progress),
) -> Result<Generated, String> {
    let p = s.opened()?;
    if p.programs.is_empty() {
        return Err(format!("project {} has no S7 program", p.name));
    }
    let _editor =
        super::editor_hold::should_hold(only).then(|| super::editor_hold::EditorHold::open(&s.log));
    let mut g = Generated::default();
    let mut retry = Vec::new();
    let mut count = Count {
        done: 0,
        total: only.map_or(0, <[Item]>::len),
        send: progress,
    };
    for (i, (program, _, pr)) in p.programs.iter().enumerate() {
        g.programs.push(program.clone());
        let w = wanted(only, program);
        if !w.all && w.blocks.is_empty() && w.sources.is_empty() && !w.symbols {
            continue;
        }
        if w.symbols {
            // everything asked for: the count grows as the folders open
            if w.all {
                count.total += 1;
            }
            symbols(s, i, pr, out, &mut g, &mut count);
        }
        let ctx = ReadCtx {
            s,
            i,
            pr,
            w: &w,
            out,
        };
        if w.all || !w.blocks.is_empty() {
            blocks(&ctx, &mut g, &mut retry, &mut count);
        }
        if w.all || !w.sources.is_empty() {
            sources(&ctx, &mut g, &mut retry, &mut count);
        }
    }
    again(s, &mut g, retry);
    Ok(g)
}

/// The symbol table as SDF: `SymbolTable.Export(file)` writes the file and opens no window (VM);
/// the table has no collection of its symbols to read one by one.
fn symbols(s: &Session, i: usize, pr: &Disp, out: &str, g: &mut Generated, count: &mut Count) {
    let file = format!("{out}\\{i}-symbols.sdf");
    let done = match pr.object("SymbolTable") {
        Ok(table) => export(&table, &file),
        Err(e) => Err(e.0),
    };
    let done = match done {
        Ok(()) => Done::Ok(file),
        Err(e) => {
            s.log.say(&format!("program {i}: symbols: {e}"));
            Done::Error(e)
        }
    };
    g.symbols.push(GenSymbols { program: i, done });
    count.one("Symbols");
}

struct ReadCtx<'a, 'b> {
    s: &'a Session,
    i: usize,
    pr: &'a Disp,
    w: &'a Wanted<'b>,
    out: &'a str,
}

fn blocks(ctx: &ReadCtx<'_, '_>, g: &mut Generated, retry: &mut Vec<Retry>, count: &mut Count<'_>) {
    let ReadCtx { s, i, pr, w, out } = *ctx;
    let Some(folder) = blocks_folder(pr) else {
        s.log.say(&format!("program {i}: no Blocks folder"));
        return;
    };
    let all = folder.members("Next");
    if w.all {
        count.total += all.len();
    }
    for x in all {
        let name = x.text("Name");
        if !is_block(&name) || (!w.all && !w.blocks.contains(&name.as_str())) {
            continue;
        }
        let file = format!("{out}\\{i}-{name}.awl");
        let done = match generate(&x, &file) {
            Ok(()) => Done::Ok(file.clone()),
            Err(e) => {
                s.log.say(&format!("{name}: {e}"));
                retry.push(Retry::Block(g.blocks.len(), x.clone(), file));
                Done::Error(e)
            }
        };
        g.blocks.push(GenBlock {
            program: i,
            symbol: x.text("SymbolicName"),
            name: name.clone(),
            done,
        });
        count.one(&name);
        if count.done.is_multiple_of(50) {
            s.log.say(&format!("{} items", count.done));
        }
    }
}

fn sources(
    ctx: &ReadCtx<'_, '_>,
    g: &mut Generated,
    retry: &mut Vec<Retry>,
    count: &mut Count<'_>,
) {
    let ReadCtx { s, i, pr, w, out } = *ctx;
    let Some(folder) = sources_folder(pr) else {
        s.log.say(&format!("program {i}: no Sources folder"));
        return;
    };
    let all = folder.members("Next");
    if w.all {
        count.total += all.len();
    }
    let mut n = 0;
    for x in all {
        let name = x.text("Name");
        if !kept_source(&name) || (!w.all && !w.sources.contains(&name.as_str())) {
            continue;
        }
        let concrete = x.int("ConcreteType");
        if is_other_source(concrete) {
            continue;
        }
        let (ext, encrypted) = source_kind(&x, concrete);
        n += 1;
        let file = format!("{out}\\{i}-src-{n}.{}", ext.unwrap_or("tmp"));
        let (ext, done) = if encrypted {
            s.log.say(&format!("source {name}: encrypted"));
            (
                ext.unwrap_or("awl"),
                Done::Error("source is encrypted".into()),
            )
        } else {
            match export(&x, &file) {
                Ok(()) => (ext.unwrap_or_else(|| inferred(&file)), Done::Ok(file)),
                Err(e) => {
                    s.log.say(&format!("source {name}: {e}"));
                    retry.push(Retry::Source(g.sources.len(), x.clone(), file));
                    (ext.unwrap_or("awl"), Done::Error(e))
                }
            }
        };
        g.sources.push(GenSource {
            program: i,
            name: name.clone(),
            ext: ext.into(),
            done,
        });
        count.one(&name);
    }
}

fn inferred(file: &str) -> &'static str {
    infer_ext(&std::fs::read(file).unwrap_or_default())
}

/// The texts that failed, once more after 5 s when there are few of them (an editor closing, a
/// project busy for a moment); many failing say something the wait does not mend.
fn again(s: &Session, g: &mut Generated, retry: Vec<Retry>) {
    if retry.is_empty() || retry.len() > 50 {
        return;
    }
    s.log
        .say(&format!("{} failed: once more after 5 s", retry.len()));
    pump(Duration::from_secs(5));
    for r in retry {
        match r {
            Retry::Block(k, x, file) => match generate(&x, &file) {
                Ok(()) => {
                    s.log
                        .say(&format!("{}: ok on the second try", g.blocks[k].name));
                    g.blocks[k].done = Done::Ok(file);
                }
                Err(e) => g.blocks[k].done = Done::Error(e),
            },
            Retry::Source(k, x, file) => match export(&x, &file) {
                Ok(()) => {
                    s.log
                        .say(&format!("{}: ok on the second try", g.sources[k].name));
                    if file.ends_with(".tmp") {
                        g.sources[k].ext = inferred(&file).into();
                    }
                    g.sources[k].done = Done::Ok(file);
                }
                Err(e) => g.sources[k].done = Done::Error(e),
            },
        }
    }
}

/// Opens a block or source in STEP 7's editor (`Edit()`).
pub fn edit(s: &Session, program: &Program, name: &str, kind: EditKind) -> Result<(), String> {
    let pr = s.program(program)?;
    let folder = match kind {
        EditKind::Block => blocks_folder(&pr).ok_or("no Blocks folder")?,
        EditKind::Source => sources_folder(&pr).ok_or("no Sources folder")?,
    };
    let item = (folder.members("Next").into_iter())
        .find(|x| x.text("Name").eq_ignore_ascii_case(name))
        .ok_or_else(|| format!("{name} not found"))?;
    item.call("Edit", vec![]).map(|_| ()).map_err(String::from)
}
