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
            HmiAction::Diff {
                a,
                b,
                json,
                all,
                html,
            } => sclbench_cli::report::hmi_diff::run(&a, &b, json, all, html.as_deref()),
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
                        "{}: a WinCC flexible .hmi project database is read by `hmi propose` from the .sclb it is kept in; `sclbench hmi add PLANT.sclb {}` keeps it and `sclbench hmi show {}` lists its tags, alarms, texts, text lists and languages (read only; screen layout, field tags and constant limits included)",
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
    /// Parse a WinCC flexible runtime project file and show its device, languages, connections, tags, screens, alarms, recipes and skipped records; for a .hmi project database show its tags, alarms, text lists, languages, screen layouts, key events and constant tag limits
    ///
    /// Accepts a compiled PDATA.FWX (.fwx), a supported OP277 ProSave .psb backup, or a .sclb holding panels; for a WinCC flexible .hmi project database (HmiEs) it reads tags (name, PLC address, data type, length/array count, connection, comment), alarms (number, class, trigger and acknowledge tag/bit with PLC address, text per language), text lists (name, entries and text per language), project languages by LCID and key events with their function actions, read only, recognised by contents rather than extension. Screen layout includes sizes, direct text fields and idle buttons with captions, numeric and symbolic fields with tag bindings, and reports unresolved items. Constant low and high tag limits are listed. Events of buttons and fields and animations are listed at their widget. For a .hmi project database, screen lifecycle events and recipes remain unread (for .fwx/.psb backups, they are read as listed above). Siemens system message texts and analog/controller alarms are counted or named as not read, and user administration is never read. `hmi add` keeps a .hmi project database whole; `hmi show`, `export`, `context` and `hmi propose` use it; `hmi dump` and `hmi extract` do not use it yet and say so. Use --panel NAME when several panels are kept.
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
    /// A WinCC flexible .hmi project database is kept whole by `hmi add`; `hmi show` reads it (tags, alarms, text lists, languages, screen layout, key events and constant limits) and `hmi propose` names from its tags. `hmi dump` does not use it yet and says so.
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
    /// Keep WinCC flexible panel backups (PDATA.FWX, supported OP277 .psb) and .hmi project databases in a .sclb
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
    /// Reads a kept `.fwx` panel or a kept WinCC flexible `.hmi` project database through the same checks: tags not understood and tags without a resolved connection are skipped with the reason; a tag's comment is shown beside its line (text and JSON) as evidence only, never proposed as a name or a comment. A project with one block folder holding blocks uses it even when other live folders are empty; several block folders with blocks are refused (run `sclbench project folders PLANT.sclb` to list them; `hmi propose` has no `--folder` option). Only an exact DB member (the same address and width) and an M/I/Q symbol of the same address and width are named; a tag inside a wider member, a wider tag, an overlap, a bit in a word, a meaningful-name refusal, an existing name and a conflict are skipped by reason and counted. Names are proposals of source `hmi`, through the same checks and store path as `propose`; nothing is accepted. The reason names the panel and tag, the connection when it is shown (always for a `.hmi` project database) and the first 12 hex digits of the kept file's SHA-256; for a `.hmi` project database it also names its format. With several PLC connections nothing is proposed until `--connection N` picks one (0-based, as `hmi show` lists them); then it works for that connection alone; several panels of either kind need `--panel NAME`, listed with their format. A second run stores no copy, and a rejected or withdrawn proposal does not come back unasked while the store remembers it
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
    /// Inputs: A and B are each a WinCC flexible .hmi project database, a PDATA.FWX (.fwx) or a supported OP277 ProSave .psb backup, recognised by content as `hmi show` does. Read only; nothing is written and no .sclb is needed.
    ///
    /// How items are paired:
    /// - Tags: exact name, then unique address/type (and connection where both know it), reported as renamed and counted as a difference; internal panel tags (no PLC address) are listed apart and do not count as a difference when only the panel has them.
    /// - Alarms: by number in order (trigger/acknowledge bit, connection where both know it, text per language; spaces-only differences are counted apart and still count as a difference).
    /// - Text lists: by entries (every entry of a repeated range kept); a unique best near match is shown as `probably NAME` (or `probably the same list` for two unnamed sides). Against a .hmi project, lists only the project has are reported as `only in the project` and do not count as a difference.
    /// - Languages and connections (names, and parameters where both hold them).
    /// - Screens: by number then name (`OverView` and `Overview` in a project against a panel are treated as the same screen, ignoring casing and header height when width matches; widgets are still compared). Equal-content widgets pair by nearest position so identical widgets shifted by a pixel are not swapped.
    /// - Limits: by tag and value (against a .hmi project, duplicate panel records are deduplicated, and limits missing from the panel whose tag is on no screen that was read are listed as `only in the project` and named under `not compared`).
    /// - Keys and buttons: global and per-screen key/widget bindings by key and trigger in order, naming screens and tags (never internal indexes). Decoded actions include SetLanguage, ActivatePreviousScreen and SetDeviceMode. Recipes are compared between two panels.
    ///
    /// What is not compared: formats lacking a section, unread widget kinds (reported with counts, once when equal on both .hmi projects or labelled `in A`/`in B` when different), unread event action content (sorted section names; password sections named only), and rows the reader did not understand (never counted as equal or different). When nothing compared differs, the text ends with `no difference in what was compared; not compared: ...`.
    ///
    /// Output and exit codes: counts per section first, rows cut to 20 unless `--all` (`--json` is always complete, with stable `sections` keys on `not_compared`). Exit 0 only when everything compared is equal; 1 on any difference or unreadable input; 2 on parse diagnostics. To compare visually, open the Guide's Evidence step and choose `Compare panels…`.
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
        /// Write a printable self-contained HTML comparison report (refuses an existing file)
        #[arg(long, conflicts_with = "json")]
        html: Option<PathBuf>,
    },
    /// Extract the complete PDATA.FWX from a supported OP277 ProSave .psb backup, including user administration
    ///
    /// A WinCC flexible .hmi project database is kept whole by `hmi add`; `hmi show` reads it (tags, alarms, text lists, languages, screen layout, key events and constant limits) and `hmi propose` names from its tags. `hmi extract` does not use it yet and says so.
    Extract {
        /// The supported OP277 ProSave .psb backup
        file: PathBuf,
        /// Path for the new PDATA.FWX file
        #[arg(long)]
        out: PathBuf,
    },
}
