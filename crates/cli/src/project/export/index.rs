//! `INDEX.md`: what lies where, what is left to name and in which order,
//! how a name is given, and which documents of the plant a name may come
//! from.

use crate::project::name_counts::Counts;
use std::path::Path;

/// A block's variables as the export counts them, as `status` does.
pub(super) struct Stat {
    pub block: String,
    pub symbol: Option<String>,
    /// A global DB: its members are counted apart from the FCs' and FBs'
    /// variables.
    pub is_db: bool,
    pub counts: Counts,
}

pub(super) struct ProgramReport {
    /// Whether the block folder holds no blocks at all.
    pub empty: bool,
    pub stats: Vec<Stat>,
    /// The blocks by level of the call graph, callees first.
    pub levels: Vec<Vec<String>>,
    /// The section of the STRUCT layouts lying in several places; empty
    /// for none.
    pub layouts: String,
    /// The section of the accesses past a DB's end; empty for none.
    pub overruns: String,
}

/// One document of the plant as the export places it.
pub(crate) struct Document {
    /// Its file under `docs/`.
    pub file: String,
    /// The name it was kept under in the project.
    pub name: String,
    pub lines: usize,
}

/// One HMI panel as the export places it.
pub(super) struct Panel {
    /// Its file under `hmi/`.
    pub file: String,
    /// The panel's name in the project.
    pub name: String,
    pub format: crate::hmi::join::PanelFormat,
    pub lines: usize,
    pub addresses: usize,
}

pub(super) fn index_md(
    store: &Path,
    programs: &[(String, String, ProgramReport)],
    refused: &[String],
    documents: &[Document],
    panels: &[Panel],
) -> String {
    let store = store.display();
    let mut out = format!(
        "# Project export\n\n\
         A read-only rendering of `{store}`, written by `sclbench export`: edits here mean nothing, \
         the folder is drawn again after every change of names (`sclbench export {store} --refresh`).\n\n\
         ## Where things are\n\n\
         - One live block folder holding blocks is exported at the root: `blocks/`, `db/`, `udt/`, `symbols.csv`, `io.csv`, `calls.md`. With several nonempty live folders, each program gets its own top-level folder (for example `Bausteine/` and `Bausteine_<id>/`, or the folder ids, as the `## Program` headings below name it) holding the same layout; `INDEX.md` stays at the root. Empty live folders are left out when the project has blocks; in a wholly empty project they are marked `(empty: no blocks)`.\n\
         - `blocks/FB10.scl`: an FC or FB lifted to SCL, `blocks/FB10.awl` its STL when it does not lift; OBs are STL, the TEMP holding their start information marked with its standard name (`// standard: OB1_PREV_CYCLE`).\n\
         - `db/DB20.db`: a DB with its members, values and comments; the writers and readers of each member follow the declarations.\n\
         - `udt/UDT5.udt`: a UDT.\n\
         - `symbols.csv`: the program's symbols, status `accepted`, `proposed`, `table` (named by the symbol table) or `positional`.\n\
         - `io.csv`: the rows of the IO list the user handed over (`sclbench io import`), each with the status of the name it gave; absent without a list (`sclbench io template` writes the table to fill).\n\
         - `docs/`: the plant's texts as the user handed them over (`sclbench docs add`), in UTF-8 with LF line breaks; absent without them. A name, a mode or a sequence the code does not say stands in them: grep them and cite `docs/FILE:LINE` in `why`.\n\
         - `calls.md`: who calls each block, with the actuals.\n\
         - Names in the files are the accepted ones and the proposals waiting; a proposal is marked `// proposed #ID: comment` at its declaration. \
         A variable still under its positional name (`STAT3`, `IN0`, `TEMP5`) is unnamed: `grep -rn 'STAT3' blocks/`.\n\
         - The first line of a block's file says its symbol, its callers and its instance DBs.\n"
    );
    if !panels.is_empty() {
        out += "\n- `hmi/`: WinCC flexible panel evidence (`sclbench hmi add`), one `hmi/PANEL.md` per panel: its connections, addresses matched against the DB layouts (and those in no block of the program), M/I/Q and screens; absent without panels.\n";
    }
    out += &documents_md(documents);
    out += &panels_md(panels);
    for (plc, prefix, report) in programs {
        out += &program_md(plc, prefix, report);
    }
    if !refused.is_empty() {
        out += "\n## Proposals the name checks refuse now\n\nNot shown in the files; `sclbench recheck` lists them.\n\n";
        for line in refused {
            out += &format!("- {line}\n");
        }
    }
    out += &crate::project::name_check::refused_names_md();
    out += &how_to_name(&store.to_string());
    out
}

fn program_md(plc: &str, prefix: &str, report: &ProgramReport) -> String {
    let place = match (prefix.is_empty(), report.empty) {
        (true, false) => " (at the export root)".to_owned(),
        (true, true) => " (empty: no blocks; at the export root)".to_owned(),
        (false, true) => format!(" (folder `{prefix}`, empty: no blocks)"),
        (false, false) => format!(" (folder `{prefix}`)"),
    };
    let mut out = format!("\n## Program {plc}{place}\n\n");
    let total = |db: bool| {
        let mut counts = Counts::default();
        let mut blocks = 0;
        for stat in report.stats.iter().filter(|s| s.is_db == db) {
            counts.sum(&stat.counts);
            blocks += 1;
        }
        (blocks, counts)
    };
    let (blocks, code) = total(false);
    let (dbs, data) = total(true);
    out += &format!(
        "- FCs and FBs: {blocks} blocks with variables, {} variables: {}.\n\
         - Global DBs: {dbs} DBs with members, {} members: {}.\n\n",
        code.variables,
        code.classes(),
        data.variables,
        data.classes(),
    );
    out += COUNTS;
    out += "Work from the bottom of the call graph up: a block's callees first, then the block, \
            so the actuals it passes to named formals tell what its variables are. Level 0 calls no block. \
            DBs come last, after the blocks that write and read them.\n\n";
    out += "| order | level | block | symbol | variables | positional | proposed | accepted | inherited | own |\n|---|---|---|---|---|---|---|---|---|---|\n";
    let mut n = 0;
    for (level, blocks) in report.levels.iter().enumerate() {
        for block in blocks {
            if let Some(stat) = report.stats.iter().find(|s| &s.block == block) {
                n += 1;
                out += &row(&n.to_string(), &level.to_string(), stat);
            }
        }
    }
    let in_graph = |s: &Stat| report.levels.iter().flatten().any(|b| *b == s.block);
    for stat in report.stats.iter().filter(|s| !in_graph(s)) {
        n += 1;
        out += &row(&n.to_string(), "-", stat);
    }
    out += &report.layouts;
    out += &report.overruns;
    out
}

/// What the classes of the counts mean, once per program.
const COUNTS: &str = "Each variable is counted once: `positional` still under its positional name with no \
    proposal the checks take (what is left to name), `proposed` a proposal waiting, `accepted`, \
    `inherited` a member of a STRUCT passed whole to a formal (a multi-instance's or a callee's \
    STRUCT parameter): S7-SCL calls it as that formal's member is called, so it takes the name \
    given there and `rename` refuses a name of its own (the refusal names the formal), `own` \
    named by the project's own declarations, and an FC's RET_VAL. `sclbench status` counts the \
    same way; `status --by-block` prints this table.\n\n";

fn row(n: &str, level: &str, s: &Stat) -> String {
    let c = &s.counts;
    format!(
        "| {n} | {level} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
        s.block,
        s.symbol.as_deref().unwrap_or(""),
        c.variables,
        c.positional,
        c.proposed,
        c.accepted,
        c.inherited,
        c.own
    )
}

fn how_to_name(store: &str) -> String {
    format!(
        "\n## How to name\n\n\
         1. Write the names as a JSON array and check them: `sclbench propose {store} --file F.json --dry-run`; without `--dry-run` they are stored as proposals.\n\
         2. One record: `{{\"block\":\"FB10\",\"var\":\"STAT3\",\"name\":\"Speed\",\"why\":\"what the name rests on\",\"comment\":\"one line\"}}` (`var` the positional name; a symbol of block SYMBOLS also takes `\"type\":\"INT\"`, a variable never).\n\
         3. One name at once: `sclbench rename {store} FB10 STAT3 Speed`; a correction of your proposal: `propose --replace`; take one back: `sclbench withdraw {store} ID`.\n\
         4. `sclbench recheck {store}` lists the proposals today's checks refuse; `--withdraw` takes them back.\n\
         5. `sclbench names {store} --block FB10` lists a block's names and proposals; `sclbench context {store} FB10` all that is known of a block. This folder is drawn again after each of these.\n\
         6. When the callers are named, go back to the callees named before them: a parameter given a placeholder (`Perm1`, `InputA`, `Y2`) or a guess now has the callers' actuals by name in `calls.md`, and an STL callee only says what it does with them.\n\
         7. Before a name goes to every DB or block holding the same STRUCT (`propose --like`, or by hand), read the block that writes the member: state or motion (a limit switch makes `IsOpen`, not `Opening`), command or feedback, its polarity (an actual passed as `NOT x`), and whether it is written at all (a member nothing writes is set from outside: name only what its readers do with it).\n"
    )
}

/// The HMI panels of the plant: what each holds and where to read it.
/// Empty without panels, so an export of a project without panels is as it
/// was.
fn panels_md(panels: &[Panel]) -> String {
    if panels.is_empty() {
        return String::new();
    }
    let projects = panels
        .iter()
        .any(|panel| panel.format == crate::hmi::join::PanelFormat::HmiProject);
    let (heading, what) = match projects {
        true => (
            "HMI panels and project databases",
            "WinCC flexible panel projects and `.hmi` project databases kept in the project \
             (`sclbench hmi add`), {} in `hmi/`: connections, the evidence grouped by DB and \
             address and then M/I/Q, named text lists and screens (not read for `.hmi`); each \
             line names the panel and its place, and addresses in no block of the program are \
             counted and listed.",
        ),
        false => (
            "HMI panels",
            "WinCC flexible panel projects kept in the project (`sclbench hmi add`), {} in \
             `hmi/`: connections, the evidence grouped by DB and address and then M/I/Q, and screens; \
             each line names the panel and its place, and addresses in no block of the program are \
             counted and listed.",
        ),
    };
    let count = match panels.len() {
        1 => "1 panel".to_owned(),
        n => format!("{n} panels"),
    };
    let what = what.replacen("{}", &count, 1);
    let mut out = format!(
        "\n## {heading}\n\n{what}\n\n| file | kept as | lines | addresses |\n|---|---|---|---|\n",
    );
    for panel in panels {
        out += &format!(
            "| `hmi/{}` | {} | {} | {} |\n",
            panel.file, panel.name, panel.lines, panel.addresses
        );
    }
    out
}

/// The documents of the plant: what each holds and how to search it. Empty
/// without documents, so a folder of a project that has none is as it was.
pub(crate) fn documents_md(documents: &[Document]) -> String {
    if documents.is_empty() {
        return String::new();
    }
    let mut out = format!(
        "\n## Documents\n\n\
         The plant's texts as they were handed over (`sclbench docs add FILE...`), {} in \
         `docs/`, UTF-8 with LF line breaks: equipment names, modes and sequences the code only \
         implies. A name taken from one says which file and line in its `why` \
         (`docs/FILE:LINE`), the lines of `docs/` being the ones to cite.\n\n\
         | file | kept as | lines |\n|---|---|---|\n",
        match documents.len() {
            1 => "1 file".to_owned(),
            n => format!("{n} files"),
        },
    );
    for document in documents {
        out += &format!(
            "| `docs/{}` | {} | {} |\n",
            document.file, document.name, document.lines
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_index_lists_the_documents_with_their_lines_and_leaves_them_out_without() {
        let documents = [Document {
            file: "manual.txt".into(),
            name: "manual.txt".into(),
            lines: 42,
        }];
        let text = index_md(Path::new("/p/a.sclb"), &[], &[], &documents, &[]);
        let part = text.find("## Documents").expect("a part of its own");
        let part = &text[part..];
        assert!(
            part.starts_with("## Documents\n\nThe plant's texts"),
            "{part}"
        );
        assert!(
            part.contains("| `docs/manual.txt` | manual.txt | 42 |"),
            "{part}"
        );
        assert!(part.contains("docs/FILE:LINE"), "{part}");
        // no documents, no part of its own; the place line still says docs/ may be there
        let none = index_md(Path::new("/p/a.sclb"), &[], &[], &[], &[]);
        assert!(!none.contains("## Documents"));
        assert!(none.contains("`docs/`: the plant's texts"));
        assert!(none.contains("## How to name"));
    }

    #[test]
    fn the_index_orders_blocks_callees_first_and_counts_names() {
        let stat = |block: &str, positional| Stat {
            block: block.to_owned(),
            symbol: None,
            is_db: block.starts_with("DB"),
            counts: Counts {
                variables: 4,
                positional,
                proposed: 1,
                accepted: 1,
                inherited: 2 - positional.min(2),
                own: 0,
            },
        };
        let report = ProgramReport {
            empty: false,
            stats: vec![stat("FC1", 2), stat("DB5", 4), stat("OB1", 3)],
            levels: vec![vec!["FC1".into()], vec!["OB1".into()]],
            layouts: String::new(),
            overruns: String::new(),
        };
        let text = index_md(
            Path::new("/p/a.sclb"),
            &[("P".into(), String::new(), report)],
            &[],
            &[],
            &[],
        );
        let fc = text.find("| FC1 |").unwrap();
        let ob = text.find("| OB1 |").unwrap();
        let db = text.find("| DB5 |").unwrap();
        assert!(fc < ob && ob < db, "{text}");
        assert!(
            text.contains(
                "- FCs and FBs: 2 blocks with variables, 8 variables: positional 5, proposed 2, accepted 2, inherited 0, own 0."
            ),
            "{text}"
        );
        assert!(
            text.contains("- Global DBs: 1 DBs with members, 4 members: positional 4,"),
            "{text}"
        );
        assert!(
            text.contains("| 1 | 0 | FC1 |  | 4 | 2 | 1 | 1 | 0 | 0 |"),
            "{text}"
        );
        assert!(text.contains("`inherited` a member of a STRUCT"), "{text}");
        // the words the checks refuse, from the checks' own lists
        assert!(text.contains("## Names the checks refuse"), "{text}");
        assert!(text.contains("CONCAT"), "{text}");
        assert!(
            text.contains("sclbench propose /p/a.sclb --file F.json --dry-run"),
            "{text}"
        );
    }
}
