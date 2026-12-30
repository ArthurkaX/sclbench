use clap::Subcommand;
use sclbench_cli::{compare, evidence, exit::Failure, import, inspect, project, report, status};
use std::path::PathBuf;

#[derive(clap::Args)]
/// Keep a STEP 7 project folder whole in a sclbench project (.sclb), created when missing
pub struct Import {
    /// The STEP 7 project folder (the one holding the .s7p file), or the .s7p file
    #[arg(long, value_name = "DIR")]
    step7: PathBuf,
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
            project,
            role,
            replace,
        } = self;
        import::run(
            &step7,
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
