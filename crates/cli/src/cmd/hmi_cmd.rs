use clap::Subcommand;
use sclbench_cli::{exit::Failure, hmi};
use std::path::PathBuf;

#[derive(clap::Args)]
/// Evidence from WinCC flexible panel projects (PDATA.FWX)
pub struct Hmi {
    #[command(subcommand)]
    action: HmiAction,
}

impl Hmi {
    pub fn run(self) -> Result<(), Failure> {
        match self.action {
            HmiAction::Show { file, panel, json } => hmi::run(&file, panel.as_deref(), json),
            HmiAction::Dump { file, panel, out } => hmi::dump(&file, panel.as_deref(), &out),
            HmiAction::Extract { file, out } => hmi::extract(&file, &out),
            HmiAction::Add {
                project,
                files,
                name,
                replace,
                json,
            } => hmi::add(&project, &files, name.as_deref(), replace, json),
            HmiAction::List { project, json } => hmi::list(&project, json),
            HmiAction::Propose {
                project,
                panel,
                connection,
                dry_run,
                json,
            } => {
                let view = sclbench_cli::project::view::ProjectView::open(&project)
                    .map_err(Failure::input)?;
                let program = match view.programs.as_slice() {
                    [only] => only,
                    [] => return Err(Failure::input("the project has no block folder")),
                    many => {
                        let nonempty: Vec<_> = many
                            .iter()
                            .filter(|p| p.entries().next().is_some())
                            .collect();
                        match nonempty.as_slice() {
                            [only] => *only,
                            _ => {
                                return Err(Failure::input(format!(
                                    "the project has {} block folders; hmi propose names one program at a time (see `sclbench project folders`)",
                                    many.len()
                                )));
                            }
                        }
                    }
                };
                let done = hmi::propose::run(
                    &project,
                    program,
                    &hmi::propose::Request {
                        panel: panel.as_deref(),
                        connection,
                        dry_run,
                        json,
                    },
                );
                match dry_run {
                    true => done,
                    false => sclbench_cli::project::export::follow(&project, done),
                }
            }
        }
    }
}

#[derive(Subcommand)]
enum HmiAction {
    /// Parse a WinCC flexible runtime project file and show its device, languages, connections, tags, screens, alarms, recipes and skipped records
    ///
    /// Accepts a compiled PDATA.FWX (.fwx), a supported OP277 ProSave .psb backup, or a .sclb holding panels. A WinCC flexible .hmi project database (HmiEs) is not supported. Use --panel NAME when several are kept.
    Show {
        /// The PDATA.FWX (.fwx) file, supported OP277 ProSave .psb backup, or .sclb
        file: PathBuf,
        /// The kept panel to show when the path is a .sclb with more than one
        #[arg(long)]
        panel: Option<String>,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// Write a readable folder of markdown files (tags, screens, events, alarms, cross-references) and extracted BMP pictures
    Dump {
        /// The PDATA.FWX (.fwx) file, supported OP277 ProSave .psb backup, or .sclb
        file: PathBuf,
        /// The kept panel to dump when the path is a .sclb with more than one
        #[arg(long)]
        panel: Option<String>,
        /// Output directory to create/write
        #[arg(long)]
        out: PathBuf,
    },
    /// Keep WinCC flexible panel projects (PDATA.FWX) in a .sclb
    ///
    /// The whole PDATA.FWX is kept byte for byte, including its user administration; a supported OP277 ProSave .psb backup is extracted first. A WinCC flexible .hmi project database is not supported. sclbench never reads or shows that part. Parse first: if any file cannot be read or extracted as a PDATA.FWX, nothing is kept. `--name` is only with one file: several panels are all called PDATA.FWX. A name kept already is refused unless `--replace`.
    Add {
        /// The .sclb project
        project: PathBuf,
        /// The PDATA.FWX (.fwx) files or supported OP277 ProSave .psb backups to keep
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// The panel's name in the project (one file only)
        #[arg(long)]
        name: Option<String>,
        /// Keep this file in place of the panel of the same name
        #[arg(long)]
        replace: bool,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// List the WinCC flexible panels kept in a .sclb
    List {
        /// The .sclb project
        project: PathBuf,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// Propose the panel's meaningful tag names for the DB members and M/I/Q symbols at their addresses
    ///
    /// A project with one block folder holding blocks uses it even when other live folders are empty; several block folders with blocks are refused. Only an exact DB member (the same address and width) and an M/I/Q symbol of the same address and width are named; a tag inside a wider member, a wider tag, an overlap, a bit in a word, a meaningful-name refusal, an existing name and a conflict are skipped by reason and counted. Names are proposals of source `hmi`, through the same checks and store path as `propose`; nothing is accepted. The reason names the panel, the tag and the address. With several PLC connections nothing is proposed until `--connection N` picks one (0-based, as `hmi show` lists them); then it works for that connection alone. A second run stores no copy, and a rejected or withdrawn proposal does not come back unasked while the store remembers it
    Propose {
        /// The .sclb project
        project: PathBuf,
        /// The kept panel to name from when the project holds several
        #[arg(long)]
        panel: Option<String>,
        /// The 0-based PLC connection index to name from when the panel has several
        #[arg(long)]
        connection: Option<usize>,
        /// Report what would be proposed; the project stays as it is
        #[arg(long)]
        dry_run: bool,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// Extract the complete PDATA.FWX from a supported OP277 ProSave .psb backup, including user administration
    Extract {
        /// The supported OP277 ProSave .psb backup
        file: PathBuf,
        /// Path for the new PDATA.FWX file
        #[arg(long)]
        out: PathBuf,
    },
}
