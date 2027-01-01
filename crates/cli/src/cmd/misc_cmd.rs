use clap::Subcommand;
use sclbench_cli::{
    compare, evidence, exit::Failure, import, inspect, io::card, project, report, status,
};
use std::path::PathBuf;

#[derive(clap::Args)]
/// Keep an S7-1500 card or STEP 7 project folder whole in a sclbench project (.sclb), created when missing
pub struct Import {
    /// The STEP 7 project folder (the one holding the .s7p file), or the .s7p file
    #[arg(long, value_name = "DIR", required_unless_present = "card")]
    step7: Option<PathBuf>,
    /// S7-1500 card folder or .img, into a new project
    #[arg(long, conflicts_with_all=["step7","role","replace"])]
    card: Option<PathBuf>,
    /// The sclbench project file, such as plant.sclb
    project: PathBuf,
    /// Role of the imported project: upload (default, the main plant project) or offline (paired offline project for reconciliation)
    #[arg(long, value_enum, default_value = "upload")]
    role: ImportRole,
    /// Replace an existing offline project (--role offline only)
    #[arg(long)]
    replace: bool,
}

impl Import {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            step7,
            card,
            project,
            role,
            replace,
        } = self;
        if let Some(source) = card {
            return card::project::import(&source, &project);
        }
        import::run(
            &step7.ok_or_else(|| Failure::input("give --step7 or --card"))?,
            &project,
            match role {
                ImportRole::Upload => import::Role::Upload,
                ImportRole::Offline => import::Role::Offline,
            },
            replace,
        )
    }
}

#[derive(clap::Args)]
/// What a project holds and what is left to do, and the commands to run next
///
/// Per program the variables of the FCs and FBs (`program` line) and the members of the global DBs (`dbs` line), each counted once in one class, as the export's INDEX.md counts them: positional (no name and no proposal the checks take: what is left to name), proposed (a proposal waiting), accepted, inherited (a member of a STRUCT passed whole to a formal, a multi-instance's or a callee's: S7-SCL calls it by that formal's member, so it is named there and a name of its own is refused), own (named by the project's own declarations, and an FC's RET_VAL). The `name layer` figures count rows of the layer (every block and the symbols), not variables. The originals are shown by kind and size; an IO list shows its file name, and `--paths` adds where they were imported from. A project with no blocks in any live block folder gets a warning line on stdout (not in JSON).
pub struct Status {
    /// A .sclb, or a STEP 7 project directory
    project: PathBuf,
    /// Print JSON instead of text
    #[arg(long)]
    json: bool,
    /// Also one line per FC, FB and global DB: variables, positional, proposed, accepted, inherited, own (the table of the export's INDEX.md)
    #[arg(long)]
    by_block: bool,
    /// Also the path each original was imported from (outside the .sclb: for a naming agent it may lead to the project the upload came from)
    #[arg(long)]
    paths: bool,
}

impl Status {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            json,
            by_block,
            paths,
        } = self;
        if let Some(store) = card::project::open(&project)? {
            return card::project::status(store, json, paths);
        }
        status::run(
            &project,
            status::Options {
                json,
                by_block,
                paths,
            },
        )
    }
}

#[derive(clap::Args)]
/// What is known of the plant besides the code: per file what it gave, and what is still missing (read only)
///
/// What is known of the plant besides the code (read only): the STEP 7 projects, the panels, the IO lists, the STEP 7 symbol tables and the documents kept in the .sclb. Per file: the addresses it holds and those the program has or uses, the names proposed and accepted from it, its conflicts. Then what is missing: the IO addresses no list describes, the global DB members with neither a name nor a comment, the kinds of file not given. Where two sources name one address differently both are quoted and none is picked; names differing only in case or in signs such as `_` and spaces are the same name here, and a panel with several PLC connections is not compared (which CPU a tag means is not known). Fill reported gaps with `io template`/`io import`, `docs add`, `hmi add` or `names-from`, then run `evidence` again; conflicts must be resolved when accepting names. Exit code 0 whatever is missing
pub struct Evidence {
    /// The .sclb
    project: PathBuf,
    /// Print JSON instead of text
    #[arg(long)]
    json: bool,
}

impl Evidence {
    pub fn run(self) -> Result<(), Failure> {
        let Self { project, json } = self;
        evidence::run(&project, json)
    }
}

#[derive(clap::Args)]
/// Write a self-contained HTML progress and demo report to one file
///
/// Summary, filterable block table, per-block STL / anonymous SCL / named SCL viewer, pipeline results.
pub struct Report {
    /// A .sclb, or a STEP 7 project directory
    project: PathBuf,
    /// Output HTML file path
    #[arg(long, value_name = "FILE.html")]
    out: PathBuf,
    /// Show the proposals waiting in the block table and lifted SCL as if accepted
    #[arg(long)]
    proposed: bool,
}

impl Report {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            out,
            proposed,
        } = self;
        report::run(&project, &out, proposed)
    }
}

#[derive(clap::Args)]
/// Inspect AWL/SCL blocks or an SDF symbol table
pub struct Inspect {
    /// AWL/SCL source or SDF symbol table files
    #[arg(required = true, value_name = "FILE")]
    files: Vec<PathBuf>,
    /// Emit one JSON record per input file
    #[arg(long)]
    json: bool,
    /// Parse and print declaration trees
    #[arg(long)]
    decl: bool,
    /// Decode displayed text (windows-1251, windows-1252, utf-8)
    #[arg(long, default_value = "windows-1251", value_name = "ENCODING")]
    encoding: String,
}

impl Inspect {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            files,
            json,
            decl,
            encoding,
        } = self;
        inspect::run(&files, json, decl, &encoding)
    }
}

#[derive(clap::Args)]
/// Compare declaration layouts between upload and offline exports
pub struct Compare {
    /// Source export of the uploaded blocks
    upload: PathBuf,
    /// Source export of the offline program
    offline: PathBuf,
    /// Print JSON instead of text
    #[arg(long)]
    json: bool,
}

impl Compare {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            upload,
            offline,
            json,
        } = self;
        compare::run(&upload, &offline, json)
    }
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum ImportRole {
    Upload,
    Offline,
}

#[derive(Subcommand)]
enum RunsAction {
    /// Record a run made outside sclbench from its JSON summary (import.json, OUT.json; kind read from the file) or text log (an import transcript or a PLCSIM smoke log with LOG.diag.txt beside it)
    Add {
        /// import or smoke (optional when --from is a JSON summary)
        #[arg(long, value_parser = ["import", "smoke"])]
        kind: Option<String>,
        /// The JSON summary or text log
        #[arg(long, value_name = "FILE")]
        from: PathBuf,
        /// A line of the user's own
        #[arg(long, default_value = "")]
        note: String,
    },
}

#[derive(clap::Args)]
/// The run ledger of a .sclb: the runs recorded in it, newest first
///
/// The run ledger of a .sclb: the builds, imports, verifications and smoke tests recorded in it, newest first; with --items ID one run's items
pub struct Runs {
    /// The .sclb
    store: PathBuf,
    /// Print JSON instead of text
    #[arg(long)]
    json: bool,
    /// The items of this run
    #[arg(long, value_name = "ID")]
    items: Option<i64>,
    #[command(subcommand)]
    action: Option<RunsAction>,
}

impl Runs {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            store,
            json,
            items,
            action,
        } = self;
        match action {
            None => project::runs::list(&store, json, items),
            Some(RunsAction::Add { kind, from, note }) => {
                let kind = kind.and_then(|k| sclbench_db::RunKind::from_code(&k));
                project::runs::add(&store, kind, &from, &note)
            }
        }
    }
}

#[derive(clap::Args)]
/// Read an S7-1500 / PLCSIM Advanced memory card (OMSSTORE): list its blocks, write them as text, read its tags
pub struct Card {
    #[command(subcommand)]
    action: CardCommand,
}

#[derive(Subcommand)]
enum CardCommand {
    /// List one line per block (kind, number, name, language, networks), then totals
    List {
        /// Card root, SIMATIC.S7S or OMSSTORE folder, or MBR/FAT32 card image file
        folder: PathBuf,
        /// Folder with the XML dictionaries (default: card-dicts in the cache folder, beside sysif.txt)
        #[arg(long)]
        dicts: Option<PathBuf>,
        /// Print JSON instead of lines
        #[arg(long)]
        json: bool,
    },
    /// Write each block's documents as OUT/<kind>/<number>_<safe name>/<document>.xml
    Xml {
        /// Card root, SIMATIC.S7S or OMSSTORE folder, or MBR/FAT32 card image file
        folder: PathBuf,
        /// New or empty output folder (the card is never written)
        out: PathBuf,
        /// Folder with the XML dictionaries (default: card-dicts in the cache folder, beside sysif.txt)
        #[arg(long)]
        dicts: Option<PathBuf>,
    },
    /// Write a folder `s7daemon-cli tia create --build` takes: flat block texts, tia-order.txt, tia-tags.txt, tia-device.txt, notes and left-out blocks
    Build {
        /// Card root, SIMATIC.S7S or OMSSTORE folder, or MBR/FAT32 card image file
        folder: PathBuf,
        /// New or empty output folder (the card is never written)
        out: PathBuf,
        /// Folder with the XML dictionaries (default: card-dicts in the cache folder, beside sysif.txt)
        #[arg(long)]
        dicts: Option<PathBuf>,
    },
    /// Write the blocks as text: OUT/{OB,FB,FC}/*.scl|*.awl, OUT/DB/*.db, OUT/UDT/*.udt (LAD and FBD networks are named, not drawn)
    Text {
        /// Card root, SIMATIC.S7S or OMSSTORE folder, or MBR/FAT32 card image file
        folder: PathBuf,
        /// New or empty output folder (the card is never written)
        out: PathBuf,
        /// Folder with the XML dictionaries (default: card-dicts in the cache folder, beside sysif.txt)
        #[arg(long)]
        dicts: Option<PathBuf>,
    },
    /// Read PLC tag tables (name, address, type, width, comment) from class 00000003
    Tags {
        /// Card root, SIMATIC.S7S, OMSSTORE folder or .img file
        folder: PathBuf,
        /// Optional CSV output path (Address;Tag;Type;Description;Device;Sheet; rows io import cannot hold are omitted and counted)
        out: Option<PathBuf>,
        /// Print JSON with all comment languages instead of a table
        #[arg(long)]
        json: bool,
        /// Folder with the XML dictionaries (default: card-dicts in the cache folder, beside sysif.txt)
        #[arg(long)]
        dicts: Option<PathBuf>,
    },
    /// Compare two S7-1500 cards (folder, .img, or card .sclb): blocks and tag tables
    Diff {
        /// First card (folder, .img, or card .sclb)
        a: PathBuf,
        /// Second card (folder, .img, or card .sclb)
        b: PathBuf,
        /// Print JSON instead of lines
        #[arg(long)]
        json: bool,
        /// Print unified diff of one block's rendered text (e.g. FB10, DB5, or block name)
        #[arg(long, value_name = "BLOCK")]
        text: Option<String>,
        /// Folder with the XML dictionaries (default: card-dicts in the cache folder, beside sysif.txt)
        #[arg(long)]
        dicts: Option<PathBuf>,
    },
}

impl Card {
    pub fn run(self) -> Result<(), Failure> {
        match self.action {
            CardCommand::List {
                folder,
                dicts,
                json,
            } => card::list(&folder, dicts.as_deref(), json),
            CardCommand::Xml { folder, out, dicts } => card::xml(&folder, &out, dicts.as_deref()),
            CardCommand::Build { folder, out, dicts } => {
                sclbench_cli::io::card_build::build(&folder, &out, dicts.as_deref())
            }
            CardCommand::Text { folder, out, dicts } => {
                sclbench_cli::io::card_text::text(&folder, &out, dicts.as_deref())
            }
            CardCommand::Tags {
                folder,
                out,
                json,
                dicts,
            } => sclbench_cli::io::card_tags::tags(&folder, out.as_deref(), json, dicts.as_deref()),
            CardCommand::Diff {
                a,
                b,
                json,
                text,
                dicts,
            } => sclbench_cli::report::card_diff::run(
                &a,
                &b,
                json,
                text.as_deref(),
                dicts.as_deref(),
            ),
        }
    }
}

/// Source-file readers such as compare bypass Store entirely. Stop before
/// they can mistake SQLite bytes for an empty source or write an output.
pub fn refuse_card_projects(matches: &clap::ArgMatches) -> Result<(), Failure> {
    for id in matches.ids() {
        let Ok(Some(paths)) = matches.try_get_many::<PathBuf>(id.as_str()) else {
            continue;
        };
        for path in paths {
            if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("sclb"))
                && matches!(sclbench_db::card::CardStore::open(path), Ok(Some(_)))
            {
                return Err(Failure::input(format!(
                    "{}: {}",
                    path.display(),
                    sclbench_db::card::REFUSAL
                )));
            }
        }
    }
    if let Some((_, sub)) = matches.subcommand() {
        refuse_card_projects(sub)?
    }
    Ok(())
}
