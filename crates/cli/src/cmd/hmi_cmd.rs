use clap::Subcommand;
use sclbench_cli::{exit::Failure, hmi};
use std::path::PathBuf;

#[derive(clap::Args)]
/// Evidence from WinCC flexible panel projects (PDATA.FWX) and `.hmi` project databases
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
            HmiAction::Diff { a, b, json, all } => hmi::diff::run(&a, &b, json, all),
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
                if project
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("hmi"))
                {
                    return Err(Failure::input(format!(
                        "{}: a WinCC flexible .hmi project database is read by `hmi propose` from the .sclb it is kept in; `sclbench hmi add PLANT.sclb {}` keeps it and `sclbench hmi show {}` lists its tags, alarms, texts, text lists and languages (read only; screens are not read yet)",
                        project.display(),
                        project.display(),
                        project.display()
                    )));
                }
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
    /// Parse a WinCC flexible runtime project file and show its device, languages, connections, tags, screens, alarms, recipes and skipped records; for a .hmi project database show its tags, alarms, texts, text lists and languages
    ///
    /// Accepts a compiled PDATA.FWX (.fwx), a supported OP277 ProSave .psb backup, or a .sclb holding panels; for a WinCC flexible .hmi project database (HmiEs) it reads tags (name, PLC address, data type, length/array count, connection, comment), alarms (number, class, trigger and acknowledge tag/bit with PLC address, text per language), text lists (name, entries and text per language) and project languages by LCID, read only, recognised by contents rather than extension. Screens are not read yet, Siemens system message texts and analog/controller alarms are counted or named as not read, and user administration is never read. `hmi add` keeps a .hmi project database whole; `hmi show`, `export`, `context` and `hmi propose` use it; `hmi dump` and `hmi extract` do not use it yet and say so. Use --panel NAME when several panels are kept.
    Show {
        /// The PDATA.FWX (.fwx) file, supported OP277 ProSave .psb backup, WinCC flexible .hmi project database (tags, alarms, texts, text lists and languages), or .sclb
        file: PathBuf,
        /// The kept panel to show when the path is a .sclb with more than one
        #[arg(long)]
        panel: Option<String>,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// Write a readable folder of markdown files (tags, screens, events, alarms, cross-references) and extracted BMP pictures
    ///
    /// A WinCC flexible .hmi project database is kept whole by `hmi add`; `hmi show` reads its tags, alarms, texts, text lists and languages (read only; screens are not read yet) and `hmi propose` names from its tags in a .sclb; `hmi dump` does not use it yet and says so.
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
    /// The whole file is kept byte for byte: a compiled PDATA.FWX (.fwx), a supported OP277 ProSave .psb backup extracted first, or a WinCC flexible .hmi project database (HmiEs). Every kept file includes its user administration, which may hold passwords; sclbench never reads or shows that part, so share the .sclb accordingly. Parse first: if any file cannot be read or parsed, nothing is kept. `--name` is only with one file: several panels are all called PDATA.FWX. A name is unique over both kinds; `--replace` replaces only the same kind, and the other kind is refused (`--name` picks another name). The receipt gives format, tags, tags with comments (.hmi), alarms, text lists, not understood, warnings, size and SHA-256.
    Add {
        /// The .sclb project
        project: PathBuf,
        /// The PDATA.FWX (.fwx) files, supported OP277 ProSave .psb backups, or WinCC flexible .hmi project databases to keep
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
    /// List the WinCC flexible panels and .hmi project databases kept in a .sclb, both kinds with their format, SHA-256 and counts
    List {
        /// The .sclb project
        project: PathBuf,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// Propose the panel's meaningful tag names for the DB members and M/I/Q symbols at their addresses
    ///
    /// Reads a kept `.fwx` panel or a kept WinCC flexible `.hmi` project database through the same checks: tags not understood and tags without a resolved connection are skipped with the reason; a tag's comment is shown beside its line (text and JSON) as evidence only, never proposed as a name or a comment. A project with one block folder holding blocks uses it even when other live folders are empty; several block folders with blocks are refused. Only an exact DB member (the same address and width) and an M/I/Q symbol of the same address and width are named; a tag inside a wider member, a wider tag, an overlap, a bit in a word, a meaningful-name refusal, an existing name and a conflict are skipped by reason and counted. Names are proposals of source `hmi`, through the same checks and store path as `propose`; nothing is accepted. The reason names the panel and tag, the connection when it is shown (always for a `.hmi` project database) and the first 12 hex digits of the kept file's SHA-256; for a `.hmi` project database it also names its format. With several PLC connections nothing is proposed until `--connection N` picks one (0-based, as `hmi show` lists them); then it works for that connection alone; several panels of either kind need `--panel NAME`, listed with their format. A second run stores no copy, and a rejected or withdrawn proposal does not come back unasked while the store remembers it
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
    /// Compare two panel files or a .hmi project database with a panel backup
    ///
    /// A and B are each a WinCC flexible .hmi project database, a PDATA.FWX (.fwx) or a supported OP277 ProSave .psb backup, recognised by content as `hmi show` does; read only, nothing is written and no .sclb is needed. Both files are brought into one common model before comparing. Tags are paired by exact name, the rest by address, type and (where both know it) connection only when unique on both sides, reported as renamed and counted as a difference; internal panel tags (no PLC address) are listed apart and do not count as a difference when only the panel has them. Alarms are paired by number in order (duplicates pair in order, the rest are only in one side; trigger bit, acknowledge bit, text per language; an alarm bit's connection is compared when both sides know it, a missing connection on one side is no difference; text differences only in spaces are counted apart as spaces only and still count as a difference). Text lists are paired by their entries: every entry of a repeated range is kept and compared by count and texts, equal entries are the same, a single best near match is shown as probably NAME with its differing entries only when unique on both sides, or as probably the same list for two unnamed sides; the rest are not paired and count as a difference. Languages, connection names and parameters (where both hold them), and for two panels screens, limits and recipes are compared; what only one format holds is named once as not compared. Rows the reader did not understand are listed as not understood with their reason and number and never count as equal or different. Text output prints counts per section first and then rows, cutting a long section to 20 rows with `and N more (--all)`; JSON is always complete. Exit 0 only when everything compared is equal; 1 when anything compared differs (including renamed tags, probably matches, not paired lists, spaces-only text differences and only-in rows) or an input cannot be read; 2 on parse diagnostics.
    Diff {
        /// The first WinCC flexible .hmi project database, PDATA.FWX (.fwx) or supported OP277 ProSave .psb backup
        a: PathBuf,
        /// The second WinCC flexible .hmi project database, PDATA.FWX (.fwx) or supported OP277 ProSave .psb backup
        b: PathBuf,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
        /// Show every row instead of cutting long sections to 20
        #[arg(long)]
        all: bool,
    },
    /// Extract the complete PDATA.FWX from a supported OP277 ProSave .psb backup, including user administration
    ///
    /// A WinCC flexible .hmi project database is kept whole by `hmi add` and read by `hmi show`; `hmi extract` does not use it yet and says so.
    Extract {
        /// The supported OP277 ProSave .psb backup
        file: PathBuf,
        /// Path for the new PDATA.FWX file
        #[arg(long)]
        out: PathBuf,
    },
}
