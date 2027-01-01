//! What the export folder holds, as a map of path to text: the blocks as the
//! agent reads them (lifted SCL, else STL, under the names accepted and
//! proposed), the DBs and UDTs, the symbols, the IO list, the plant's
//! documents, the call graph and the index. The texts are the ones `view`
//! renders: this module places them, marks the proposed names and adds what a
//! reader of one file wants beside it.

use super::{
    graph::{self, Callers},
    index::{self, Document, ProgramReport, Stat},
    layouts::Layouts,
    mark::{self, Proposal},
    overruns, passes,
};
use crate::{
    exit::Failure,
    project::{
        name_counts::Layer,
        rendered,
        var_uses::Users,
        variables::Variable,
        view::{
            BlockEntry, ExportCalls, NameRow, NameSource, NameStatus, ProgramView, ProjectView,
            Reading,
        },
    },
};
use sclbench_s7p::BlockType;
use std::{collections::BTreeMap, path::Path};

pub(super) type Files = BTreeMap<String, String>;

/// Every file of the export of `path` by its path in the folder.
pub(super) fn build(path: &Path) -> Result<Files, Failure> {
    let view = ProjectView::open_proposed(path).map_err(Failure::input)?;
    let store = sclbench_db::Store::open(path).map_err(|e| Failure::input(e.to_string()))?;
    let rows = store
        .names(None)
        .map_err(|e| Failure::input(e.to_string()))?;
    let plcs = rendered::plcs(&view);
    // Empty live block folders are not part of the export when any folder has
    // blocks; a wholly empty project still gets its sections, marked empty.
    let keep_empty = !plcs
        .iter()
        .any(|(_, program)| program.entries().next().is_some());
    let shown: Vec<(String, &ProgramView)> = plcs
        .into_iter()
        .filter(|(_, program)| keep_empty || program.entries().next().is_some())
        .collect();
    let single = shown.len() == 1;
    let panels = crate::hmi::export::panels(&store, &shown)?;
    let mut files = Files::new();
    let mut reports = Vec::new();
    for (plc, program) in &shown {
        let program = *program;
        let prefix = match single {
            true => String::new(),
            false => format!("{plc}/"),
        };
        let pointers = hmi_pointers(&panels, program.id());
        let place = Place {
            path,
            rows: &rows,
            layer: Layer::of(&rows, program.id()),
            program,
            prefix: &prefix,
            hmi: &pointers,
        };
        let report = place.render(&mut files)?;
        if let Some(io) = place.io_csv() {
            files.insert(format!("{prefix}io.csv"), io);
        }
        reports.push((plc.clone(), prefix, report));
    }
    let placed = documents(&store)?;
    for item in &placed {
        files.insert(format!("docs/{}", item.document.file), item.text.clone());
    }
    let documents: Vec<Document> = placed.into_iter().map(|p| p.document).collect();
    let mut panel_index = Vec::new();
    for panel in &panels {
        files.insert(format!("hmi/{}", panel.file), panel.text.clone());
        panel_index.push(index::Panel {
            file: panel.file.clone(),
            name: panel.name.clone(),
            format: panel.format,
            lines: panel.lines,
            addresses: panel.joins.iter().map(|j| j.groups.len()).sum(),
        });
    }
    let index_text = index::index_md(path, &reports, &view.refused, &documents, &panel_index);
    files.insert("INDEX.md".to_owned(), index_text);
    Ok(files)
}

/// One pointer line per DB that has panel evidence, by DB number.
fn hmi_pointers(
    panels: &[crate::hmi::export::PanelExport],
    program: &str,
) -> BTreeMap<u16, String> {
    let mut by_db: BTreeMap<u16, Vec<(String, usize)>> = BTreeMap::new();
    for panel in panels {
        for join in panel.joins.iter().filter(|j| j.program == program) {
            for db in crate::hmi::join::dbs_with_evidence(join) {
                let count = join.db_addresses(db);
                if count > 0 {
                    by_db
                        .entry(db)
                        .or_default()
                        .push((panel.file.clone(), count));
                }
            }
        }
    }
    by_db
        .into_iter()
        .map(|(db, found)| {
            let total: usize = found.iter().map(|(_, n)| *n).sum();
            let list = found
                .iter()
                .map(|(file, n)| match found.len() {
                    1 => format!("hmi/{file}"),
                    _ => format!("hmi/{file} ({n})"),
                })
                .collect::<Vec<_>>()
                .join(", ");
            (
                db,
                format!("// HMI panel evidence: {total} address(es) in {list}"),
            )
        })
        .collect()
}

/// The plant's documents as the export shows them: `docs/<name>.txt` in
/// UTF-8 with LF line breaks (a document of another encoding or line breaks
/// reads the same), and what the index says of each. Two documents whose
/// file would be one name (`a.txt` and `a.md` both become `<stem>.txt`, and
/// `Manual.txt` against `manual.md` on a filesystem that folds case) are
/// told apart by the id; a name that cannot be a file's is spelled with `_`.
fn documents(store: &sclbench_db::Store) -> Result<Vec<Placed>, Failure> {
    let stored = store
        .documents()
        .map_err(|e| Failure::input(e.to_string()))?;
    Ok(place_documents(stored))
}

pub(crate) fn place_documents(stored: Vec<sclbench_db::Document>) -> Vec<Placed> {
    let mut taken = std::collections::BTreeSet::new();
    let mut placed = Vec::new();
    for document in stored {
        let stem = doc_stem(&document.name);
        let mut file = format!("{stem}.txt");
        // a filesystem that folds case sees `Manual.txt` and `manual.txt`
        // as one file, so the names are held in lower case
        if !taken.insert(file.to_lowercase()) {
            file = format!("{stem} #{}.txt", document.id);
            taken.insert(file.to_lowercase());
        }
        let text = doc_text(&document.bytes);
        placed.push(Placed {
            document: Document {
                lines: text.lines().count(),
                name: document.name,
                file,
            },
            text,
        });
    }
    placed
}

/// One document of the export: what the index says of it, and the text of
/// its file under `docs/`.
pub(crate) struct Placed {
    pub(crate) document: Document,
    pub(crate) text: String,
}

/// The file name of a document without its extension, made one a file can
/// have.
fn doc_stem(name: &str) -> String {
    let stem = match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    };
    let cleaned: String = stem
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let cleaned = cleaned.trim_matches('.').trim().to_owned();
    match cleaned.is_empty() {
        true => "document".to_owned(),
        false => cleaned,
    }
}

/// A document's text as the export writes it: UTF-8, LF.
fn doc_text(bytes: &[u8]) -> String {
    let read = crate::text::read(bytes);
    read.text
}

/// One program being placed.
struct Place<'a> {
    path: &'a Path,
    rows: &'a [NameRow],
    /// The names of the layer, to count the variables by class.
    layer: Layer,
    program: &'a ProgramView,
    /// The folder of the program inside the export, with its `/`.
    prefix: &'a str,
    /// One pointer line per DB with panel evidence.
    hmi: &'a BTreeMap<u16, String>,
}

impl Place<'_> {
    fn render(&self, files: &mut Files) -> Result<ProgramReport, Failure> {
        let program = self.program;
        let ExportCalls {
            callers,
            db_users: mut users,
            start_info,
            instance_dbs,
        } = program.export_calls(self.path)?;
        let code: Vec<&BlockEntry> = program
            .entries()
            .filter(|e| matches!(e.kind, BlockType::Ob | BlockType::Fc | BlockType::Fb))
            .collect();
        let sources = program.code_texts(&code, Reading::Code);
        let texts: BTreeMap<&str, String> = program
            .texts()
            .into_iter()
            .filter_map(|(entry, text)| Some((entry.name.as_str(), text.ok()?)))
            .collect();
        let lifted: Vec<(&str, &sclbench_lift::Block)> = sources
            .iter()
            .filter_map(|s| Some((s.entry.name.as_str(), s.ast.as_ref()?)))
            .collect();
        let layouts = self.layouts(&callers, &lifted);
        let overruns = overruns::markdown(&sources);
        let mut stats = Vec::new();
        let mut put = |name: String, text: String| {
            files.insert(format!("{}{name}", self.prefix), text);
        };
        for source in sources {
            let entry = source.entry;
            let marked = self.mark(&entry.name, &source.text, &mut stats, entry, &layouts);
            // an OB's TEMP0..n hold its start information: the standard names
            // say what the code reads there (OB1_PREV_CYCLE passed to an FC)
            let start_info = start_info.get(&entry.name).map_or(&[][..], Vec::as_slice);
            let marked = match start_info.is_empty() {
                true => marked,
                false => crate::project::core::ob_start::annotate(&marked, start_info),
            };
            let ext = match source.kind {
                crate::project::view::CodeKind::Scl => "scl",
                crate::project::view::CodeKind::Stl => "awl",
            };
            let head = self.code_header(entry, &callers, &instance_dbs);
            put(
                format!("blocks/{}.{ext}", entry.name),
                format!("{head}\n{marked}"),
            );
        }
        self.render_data_blocks(&texts, &mut users, &mut stats, &layouts, &mut put);
        put(
            "calls.md".to_owned(),
            graph::calls_md(&callers, |b| self.symbol_of(b)),
        );
        put("symbols.csv".to_owned(), self.symbols_csv());
        Ok(ProgramReport {
            empty: program.entries().next().is_none(),
            stats,
            levels: graph::levels(&callers),
            layouts: layouts.markdown(),
            overruns,
        })
    }

    fn render_data_blocks(
        &self,
        texts: &BTreeMap<&str, String>,
        users: &mut BTreeMap<String, Vec<crate::project::var_uses::Users>>,
        stats: &mut Vec<Stat>,
        layouts: &Layouts,
        put: &mut dyn FnMut(String, String),
    ) {
        for entry in self.program.entries() {
            let Some(text) = texts.get(entry.name.as_str()) else {
                continue;
            };
            match entry.kind {
                BlockType::Db => {
                    let (mut head, tail) = self.db_notes(entry, users.remove(&entry.name));
                    if let Ok(db) = u16::try_from(entry.number)
                        && let Some(pointer) = self.hmi.get(&db)
                    {
                        head += &format!("\n{pointer}");
                    }
                    let marked = self.mark(&entry.name, text, stats, entry, layouts);
                    put(
                        format!("db/{}.db", entry.name),
                        format!("{head}\n{marked}{tail}"),
                    );
                }
                BlockType::Udt => {
                    let marked = self.mark(&entry.name, text, stats, entry, layouts);
                    let head = format!("// {}{}\n", entry.name, self.symbol_part(entry));
                    put(format!("udt/{}.udt", entry.name), format!("{head}{marked}"));
                }
                _ => {}
            }
        }
    }

    fn symbol_of(&self, block: &str) -> Option<String> {
        let entry = self.program.entry(block)?;
        self.program.block_symbol(entry)
    }

    fn symbol_part(&self, entry: &BlockEntry) -> String {
        self.program
            .block_symbol(entry)
            .map_or(String::new(), |s| format!(" \"{s}\""))
    }

    /// `// FB10 "Name" | called by FC1, OB1 | instance DBs DB20, DB21`
    fn code_header(
        &self,
        entry: &BlockEntry,
        callers: &Callers,
        instance_dbs: &BTreeMap<u16, Vec<String>>,
    ) -> String {
        let mut head = format!("// {}{}", entry.name, self.symbol_part(entry));
        let by = graph::callers_of(callers, &entry.name);
        if entry.liftable() {
            head += &match by.is_empty() {
                true => " | called by no block".to_owned(),
                false => format!(" | called by {}", by.join(", ")),
            };
        }
        if entry.kind == BlockType::Fb {
            let dbs = instance_dbs
                .get(&(entry.number as u16))
                .map_or(&[][..], Vec::as_slice);
            if !dbs.is_empty() {
                head += &format!(" | instance DBs {}", dbs.join(", "));
            }
        }
        head
    }

    /// The STRUCT layouts lying in more than one place of the program's
    /// code blocks and global DBs (an instance DB holds its FB's variables,
    /// told there), the places passed into each other by the calls of
    /// `callers` and the statements of the `lifted` blocks told apart.
    fn layouts(&self, callers: &Callers, lifted: &[(&str, &sclbench_lift::Block)]) -> Layouts {
        let instance = |e: &BlockEntry| {
            u16::try_from(e.number)
                .ok()
                .and_then(|db| self.program.instance_fb(db))
        };
        let blocks: Vec<(String, Vec<Variable>)> = self
            .program
            .entries()
            .filter(|e| match e.kind {
                BlockType::Ob | BlockType::Fc | BlockType::Fb => true,
                BlockType::Db => instance(e).is_none(),
                _ => false,
            })
            .filter_map(|e| Some((e.name.clone(), self.program.variables(&e.name)?)))
            .collect();
        let symbols = self.program.blocks_by_symbol();
        let resolver = passes::Resolver {
            vars: blocks
                .iter()
                .map(|(name, vars)| (name.as_str(), vars.as_slice()))
                .collect(),
            symbols: &symbols,
            instances: (self.program.entries())
                .filter(|e| e.kind == BlockType::Db)
                .filter_map(|e| Some((e.name.clone(), format!("FB{}", instance(e)?))))
                .collect(),
        };
        let mut links = resolver.call_links(callers);
        for (block, ast) in lifted {
            links.extend(resolver.code_links(block, ast));
        }
        Layouts::find(&blocks, &links)
    }

    /// The header of a DB's file, and the users of its members after it.
    fn db_notes(&self, entry: &BlockEntry, users: Option<Vec<Users>>) -> (String, String) {
        let mut head = format!("// {}{}", entry.name, self.symbol_part(entry));
        let fb = u16::try_from(entry.number)
            .ok()
            .and_then(|db| self.program.instance_fb(db));
        if let Some(fb) = fb {
            head += &format!(" | instance DB of FB{fb}: its members are the FB's variables");
            return (head, String::new());
        }
        let (Some(vars), Some(users)) = (self.program.variables(&entry.name), users) else {
            return (head + " | global DB", String::new());
        };
        head += &format!(" | global DB, {} members", vars.len());
        let mut tail = String::from(
            "\n// ---- users of the members, as `sclbench vars` counts them (path, type, who)\n",
        );
        for (v, who) in vars.iter().zip(&users) {
            tail += &format!("// {}\t{}\t{}\n", v.name, v.ty, users_text(who));
        }
        (head, tail)
    }

    /// `text` with the proposals of `block` marked; the block's counts go
    /// to `stats`.
    fn mark(
        &self,
        block: &str,
        text: &str,
        stats: &mut Vec<Stat>,
        entry: &BlockEntry,
        layouts: &Layouts,
    ) -> String {
        let vars = self.program.variables(block).unwrap_or_default();
        let proposals = self.proposals(block, &vars);
        if !vars.is_empty() {
            stats.push(Stat {
                block: block.to_owned(),
                symbol: self.program.block_symbol(entry),
                is_db: entry.kind == BlockType::Db,
                counts: self.layer.counts(block, &vars),
            });
        }
        mark::mark_declarations(text, &proposals, &layouts.notes_of(block))
    }

    /// The proposals waiting of `block` that its variables show, by the
    /// path each is shown by; a proposal the name checks refused today is
    /// not shown, so not among them.
    fn proposals(&self, block: &str, vars: &[Variable]) -> BTreeMap<String, Proposal> {
        let mut found = BTreeMap::new();
        for row in self.waiting().filter(|r| r.var.block == block) {
            let shown = vars
                .iter()
                .find(|v| v.var == row.var.var && v.shown_leaf() == row.name);
            if let Some(v) = shown {
                found.insert(
                    v.name.clone(),
                    Proposal {
                        id: row.id,
                        comment: row.comment.clone(),
                    },
                );
            }
        }
        found
    }

    fn waiting(&self) -> impl Iterator<Item = &NameRow> {
        self.rows
            .iter()
            .filter(|r| r.status == NameStatus::Proposed && r.var.program == self.program.id())
    }

    /// The rows of the user's IO list as the store keeps them (`io-truth`
    /// names: the address, the tag, the description and where in the file
    /// it stood), with their status now; none when no list was imported.
    fn io_csv(&self) -> Option<String> {
        let mut out = String::from("address,tag,description,status,source\n");
        let mut any = false;
        for row in self.rows.iter().filter(|r| {
            r.source == NameSource::IoTruth
                && r.var.program == self.program.id()
                && r.var.block == "SYMBOLS"
        }) {
            any = true;
            let status = row.status.code();
            out += &csv_line(&[&row.var.var, &row.name, &row.comment, status, &row.why]);
        }
        any.then_some(out)
    }

    fn symbols_csv(&self) -> String {
        let mut out = String::from("address,name,type,comment,status,users,proposal\n");
        let waiting: Vec<&NameRow> = self
            .waiting()
            .filter(|r| r.var.block == "SYMBOLS")
            .collect();
        for symbol in self.program.symbols() {
            let v = &symbol.variable;
            let proposal = waiting
                .iter()
                .rev()
                .find(|r| r.var.var == v.var && r.name == v.name);
            let status = match (proposal, v.is_unnamed(), v.name != v.declared) {
                (Some(_), _, _) => "proposed",
                (None, true, _) => "positional",
                (None, false, true) => "accepted",
                (None, false, false) => "table",
            };
            let users = symbol
                .users
                .iter()
                .map(|u| format!("{} x{}", u.block, u.times))
                .collect::<Vec<_>>()
                .join("; ");
            let id = proposal.map_or(String::new(), |r| r.id.to_string());
            out += &csv_line(&[&v.var, &v.name, &v.ty, &symbol.comment, status, &users, &id]);
        }
        out
    }
}

/// `writers FC2, FC3 | readers FB10 | maybe FC7`, `unused` for none.
fn users_text(users: &Users) -> String {
    let parts: Vec<String> = [
        ("writers", &users.writers),
        ("readers", &users.readers),
        ("maybe", &users.maybe),
    ]
    .iter()
    .filter(|(_, list)| !list.is_empty())
    .map(|(what, list)| format!("{what} {}", list.join(", ")))
    .collect();
    match parts.is_empty() {
        true => "unused".to_owned(),
        false => parts.join(" | "),
    }
}

fn csv_line(fields: &[&str]) -> String {
    let quoted: Vec<String> = fields.iter().map(|f| csv_field(f)).collect();
    quoted.join(",") + "\n"
}

fn csv_field(field: &str) -> String {
    match field.contains([',', '"', '\n', '\r']) {
        true => format!("\"{}\"", field.replace('"', "\"\"")),
        false => field.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_csv_field_is_quoted_when_it_needs_to_be() {
        assert_eq!(
            csv_line(&["a", "b,c", "d\"e", ""]),
            "a,\"b,c\",\"d\"\"e\",\n"
        );
    }

    #[test]
    fn users_are_listed_by_how_they_touch_a_member() {
        let users = Users {
            writers: vec!["FC2".into(), "FC3".into()],
            readers: vec!["FB10".into()],
            maybe: Vec::new(),
        };
        assert_eq!(users_text(&users), "writers FC2, FC3 | readers FB10");
        assert_eq!(users_text(&Users::default()), "unused");
    }
}
