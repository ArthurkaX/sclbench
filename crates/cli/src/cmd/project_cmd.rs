use clap::Subcommand;
use sclbench_cli::{exit::Failure, project};
use std::path::PathBuf;

#[derive(clap::Args)]
/// Commands on a STEP 7 project: its folder or a .sclb keeping it
///
/// Commands on a STEP 7 project: its directory (the one holding the .s7p file) or a .sclb keeping it
pub struct Project {
    #[command(subcommand)]
    action: ProjectCommand,
}

impl Project {
    pub fn run(self) -> Result<(), Failure> {
        match self.action {
            ProjectCommand::Folders { project, json } => project::folders::run(&project, json),
            ProjectCommand::Blocks {
                project,
                folder,
                json,
            } => project::blocks::run(&project, folder.as_deref(), json),
            ProjectCommand::Dump {
                project,
                block,
                folder,
                subblock,
            } => project::dump::run(&project, folder.as_deref(), &block, subblock),
            ProjectCommand::DiffText {
                project,
                block,
                folder,
                without_initial_values,
                names_from,
                ignore_label_names,
                json,
            } => run_diff_text(
                &project,
                folder.as_deref(),
                &block,
                without_initial_values,
                names_from.as_deref(),
                ignore_label_names,
                json,
            ),
            ProjectCommand::Stl {
                project,
                block,
                folder,
                names_from,
                out,
                generate_source,
                raw,
                offsets,
                registers,
            } => {
                if let Some(request) = generate_source {
                    project::stl::generate::run(
                        &project,
                        &request,
                        out.as_deref().expect("requires --out"),
                    )
                } else {
                    run_stl(
                        &project,
                        folder.as_deref(),
                        block.as_deref(),
                        out.as_deref(),
                        &names_from,
                        raw,
                        (offsets, registers),
                    )
                }
            }
            ProjectCommand::Lift {
                project,
                block,
                folder,
                names_from,
                out,
                report,
                model_report,
            } => project::lift::run(
                &project,
                folder.as_deref(),
                &names_from,
                block.as_deref(),
                out.as_deref(),
                report.as_deref(),
                model_report.as_deref(),
            ),
            ProjectCommand::Failsafe {
                project,
                folder,
                json,
                all,
                out,
            } => sclbench_cli::report::failsafe::run(
                &project,
                folder.as_deref(),
                json,
                all,
                out.as_deref(),
            ),
            ProjectCommand::Sources {
                project,
                folder,
                json,
                diff,
                ignore_missing_initials,
                extract,
                source,
                out,
                mnemonics,
                utc_offset,
            } => project::sources::run(
                &project,
                &project::sources::Options {
                    folder,
                    json,
                    diff,
                    ignore_missing_initials,
                    extract,
                    source,
                    out,
                    mnemonics,
                    zone: utc_offset
                        .map_or(project::sources::Zone::Here, project::sources::Zone::Fixed),
                },
            ),
            other => run_other(other),
        }
    }
}

fn run_other(command: ProjectCommand) -> Result<(), Failure> {
    match command {
        ProjectCommand::Stamps {
            project,
            folder,
            json,
        } => project::stamps::run(&project, &project::stamps::Options { folder, json }),
        ProjectCommand::Verify {
            project,
            folder,
            oracle,
            json,
            explain,
            language,
            raw,
            names_from,
        } => project::verify::run(
            &project,
            &project::verify::Options {
                folder,
                oracle,
                json,
                explain,
                language,
                raw,
                names_from,
            },
        ),
        ProjectCommand::Restore { project, dir, json } => {
            project::restore::run(&project, &dir, json)
        }
        _ => unreachable!(),
    }
}

#[allow(clippy::too_many_arguments)]
fn run_diff_text(
    project: &std::path::Path,
    folder: Option<&str>,
    block: &str,
    without_initial_values: bool,
    names_from: Option<&str>,
    ignore_label_names: bool,
    json: bool,
) -> Result<(), Failure> {
    project::stl::run_diff_text(
        project,
        folder,
        block,
        without_initial_values,
        names_from,
        ignore_label_names,
        json,
    )
}

fn run_stl(
    project: &std::path::Path,
    folder: Option<&str>,
    block: Option<&str>,
    out: Option<&std::path::Path>,
    names_from: &[String],
    raw: bool,
    (offsets, registers): (bool, bool),
) -> Result<(), Failure> {
    project::stl::run(
        project,
        folder,
        match (block, out) {
            (Some(block), _) => project::stl::Target::Block(block),
            (None, Some(dir)) => project::stl::Target::Out(dir),
            (None, None) => unreachable!("clap requires a block or --out"),
        },
        names_from,
        raw,
        &project::stl::Annotations {
            offsets,
            registers,
            exact_reals: false,
            ignore_label_names: false,
            written_calls: true,
        },
    )
}

#[derive(Subcommand)]
enum ProjectCommand {
    /// List the block folders of the project, with the S7 program names where the project links them; text output warns when no live folder holds any blocks
    Folders {
        /// Project directory (holding the .s7p file) or a .sclb
        project: PathBuf,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// List the blocks of the project or of one folder
    Blocks {
        /// Project directory (holding the .s7p file) or a .sclb
        project: PathBuf,
        /// Block folder id as listed by `project folders` (default: all folders)
        #[arg(long)]
        folder: Option<String>,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// Hex-dump a block's stored subblocks
    Dump {
        /// Project directory (holding the .s7p file) or a .sclb
        project: PathBuf,
        /// Block name such as FC12, FB3, DB100, OB1 (case-insensitive)
        block: String,
        /// Block folder id as listed by `project folders` (default: search all folders; use the first matching block)
        #[arg(long)]
        folder: Option<String>,
        /// Select a SUBBLKTYP code (defaults to the block's code subblock, or its first subblock)
        #[arg(long)]
        subblock: Option<usize>,
    },
    /// The text of a block for the online difference view
    ///
    /// A code block's declarations and STL as `project stl` prints them; a DB's attributes,
    /// structure/types and initial values without its `BEGIN` actual/online values, ending with
    /// a note that equal DB texts can still differ in those values and that `project stl` prints
    /// them. With `--without-initial-values` a DB's initial values are left out; `--json` gives
    /// kind, text and whether that side has initial values.
    DiffText {
        /// Project directory (holding the .s7p file) or a .sclb
        project: PathBuf,
        /// Block name such as FC12, FB3, DB100, OB1 (case-insensitive)
        block: String,
        /// Block folder id as listed by `project folders` (default: search all folders; use the first matching block)
        #[arg(long)]
        folder: Option<String>,
        /// Leave out a DB's initial values
        #[arg(long)]
        without_initial_values: bool,
        /// Name the block's variables from a donor: a block folder of this project or another project,
        /// `PATH[:FOLDER]` (same rule as `project stl --names-from`)
        #[arg(long, value_name = "FOLDER|PROJECT[:FOLDER]", help = NAMES_FROM_HELP)]
        names_from: Option<String>,
        /// Render labels in the neutral order-of-definition form (`M001`, ...), not their stored names
        #[arg(long)]
        ignore_label_names: bool,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// Decode a block to STL/AWL text (a DB or UDT to its source)
    Stl {
        /// Project directory (holding the .s7p file) or a .sclb
        project: PathBuf,
        /// Block name such as FC12, FB3, DB100, OB1 (case-insensitive); omit it with --out
        block: Option<String>,
        /// Block folder id as listed by `project folders` (default: search all folders; use the first matching block)
        #[arg(long)]
        folder: Option<String>,
        #[arg(long, value_name = "FOLDER|PROJECT[:FOLDER]", help = NAMES_FROM_HELP)]
        names_from: Vec<String>,
        /// Write every block as DIR/FCn.awl, DIR/DBn.awl, ... and print one status line per block, decoding the
        /// project once (a block at a time reads the whole folder again each time). DIR must be empty or new
        #[arg(long, value_name = "DIR", conflicts_with_all = ["block", "raw"], required_unless_present = "block")]
        out: Option<PathBuf>,
        /// For s7daemon, read a list of FOLDER BLOCK lines and write only supported
        /// DB and UDT sources as DIR/FOLDER/BLOCK.awl (ANSI, CRLF). One tab-separated
        /// status per request gives folder, block and byte count or a fallback reason.
        #[arg(long, value_name="LIST", requires="out", conflicts_with_all=["folder","names_from","offsets","registers","block","raw"])]
        generate_source: Option<PathBuf>,
        /// Print the code bytes as hex instead of decoding
        #[arg(long)]
        raw: bool,
        /// Prefix every instruction line with its byte offset in the code subblock
        #[arg(long, conflicts_with = "raw")]
        offsets: bool,
        /// Append what the address registers hold before each instruction (`AR2+P#2.0`: the entry value moved by 2.0; `?`: unknown)
        #[arg(long, conflicts_with = "raw")]
        registers: bool,
    },
    /// List a program's failsafe blocks and write a printable page, all marked NOT VERIFIED
    ///
    /// Groups blocks by their header language, author and DB origin (user logic, user F-DB,
    /// Siemens library, made by the safety compiler, origin not known), and never generates
    /// failsafe blocks or their source.
    Failsafe {
        /// Project directory (holding the .s7p file) or a .sclb
        project: PathBuf,
        /// Block folder id as listed by `project folders` (default: all folders)
        #[arg(long)]
        folder: Option<String>,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
        /// List every block of the library and generated groups too, one line each
        #[arg(long)]
        all: bool,
        /// Write the self-contained printable HTML page to FILE (must not exist)
        #[arg(long, value_name = "FILE.html")]
        out: Option<PathBuf>,
    },
    /// Lift an FC or FB compiled from S7-SCL back to SCL source, or every FC and FB into a directory
    Lift {
        /// Project directory (holding the .s7p file) or a .sclb
        project: PathBuf,
        /// Block name such as FC12 or FB3 (case-insensitive); omit it for every FC and FB with --out
        block: Option<String>,
        /// Block folder id as listed by `project folders`; defaults to the only live folder with blocks, needed when several live folders have blocks
        #[arg(long)]
        folder: Option<String>,
        #[arg(long, value_name = "FOLDER|PROJECT[:FOLDER]", help = NAMES_FROM_HELP)]
        names_from: Vec<String>,
        /// Write every FC and FB as DIR/FCn.scl, DIR/FBn.scl and print one status line per block
        /// (with a block, only that one, beside the files of earlier runs). DIR must be empty or
        /// new without a block, so that it holds this run alone; refused blocks get no file and
        /// the exit status is 0 once the run completes
        #[arg(long, value_name = "DIR", required_unless_present = "block")]
        out: Option<PathBuf>,
        /// Also write a JSON line per block to FILE: what the code tells of
        /// Scl_CreateDebugInfo (verdict, the signs by offset), whether the source says it,
        /// and the jumps that refused it
        #[arg(long, value_name = "FILE")]
        report: Option<PathBuf>,
        /// Also write a JSON line per FC and FB to FILE with the forward model's verdict
        /// on each basic block of the lifted blocks: equal, differs (with the first step
        /// that differs) or outside the model
        #[arg(long, value_name = "FILE")]
        model_report: Option<PathBuf>,
    },
    /// The program's sources against its blocks: which source defines which block, and whether they are in step
    ///
    /// One line per source and per block, from the project's files alone (no STEP 7). A source's blocks are the
    /// block headers of its text (FUNCTION FC 12, FUNCTION_BLOCK "Motor" through the symbol table); its time is the
    /// editor's last save, or its creation when it was never saved (kept in UTC, shown in this PC's time zone);
    /// a block's time is its latest code or interface time stamp. Per source: in step (every block it defines
    /// compiled at or after its time), source newer (not compiled: saved after its blocks), block newer than its
    /// source (written again by another source or editor: an SCL block no longer in SCL, an AWL source's block in
    /// SCL, or one block of a batch written more than 15 minutes after the rest), block missing (or a symbol the
    /// symbol table lacks). Per block: the same against its source, two sources (defined by more than one: the
    /// newer named), no source (an OB, FC or FB in SCL or STL that no source defines). Blocks of Siemens'
    /// libraries (author SIMATIC), DBs, UDTs and LAD/FBD blocks need no source. Time stamps cannot tell a block
    /// compiled late from one edited apart: --diff shows the texts. --extract takes the AWL slice of one block;
    /// see --extract and --source for choosing when two sources define it. Exit 1 on anything but in step
    Sources {
        /// Project directory (holding the .s7p file) or a .sclb
        project: PathBuf,
        /// Block folder id of the program, as listed by `project folders` (the only live folder with blocks by default)
        #[arg(long)]
        folder: Option<String>,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
        /// Show the text of BLOCK in its source against the block's own text (lifted SCL for an SCL block,
        /// decoded STL otherwise) as a line diff after the same normalization of both sides (comments, blanks,
        /// case of code, one statement a line). Evidence for a reader, not a verdict: a lifted block differs from
        /// its source in form where the compiled code is the same. Exit 1 when the normalized texts differ, as diff
        #[arg(long, value_name = "BLOCK", conflicts_with = "json")]
        diff: Option<String>,
        /// With --diff, do not count source declaration initial values as a difference when
        /// the block has none at all (never for a DB or UDT); off by default
        #[arg(long, requires = "diff")]
        ignore_missing_initials: bool,
        /// Write the exact lines of BLOCK in its AWL source to FILE; FILE must not exist. With
        /// --source NAME take BLOCK from that source (as `project sources` prints the name,
        /// compared case-insensitively as STEP 7 compares source names); refuse an unknown
        /// source or one that does not define BLOCK (naming the sources that do); only the sources
        /// of the --folder's program count. Without --source, a block two sources define is
        /// refused with each source's name, time, listing state and (where the listing's
        /// comparison can tell) whether its text of the block is the same as the block's; the
        /// last line says to give --source. When all defining slices are byte-identical after
        /// line ends it extracts the first and says on stderr which sources agree. With
        /// --mnemonics english, translate the German STL mnemonics of the slice and print the
        /// changed statement count and counts per mnemonic pair. Refuses an SCL source, an
        /// unknown block, a block no source defines, or text that is English or mixed, with
        /// every reason and its line number
        #[arg(long, value_name = "BLOCK", conflicts_with_all = ["json", "diff"], requires = "out")]
        extract: Option<String>,
        /// Take BLOCK from this source for --extract, named as `project sources` prints it;
        /// compared case-insensitively as STEP 7 compares source names
        #[arg(long, value_name = "NAME", requires = "extract")]
        source: Option<String>,
        /// File for --extract (must not exist)
        #[arg(long, value_name = "FILE", requires = "extract")]
        out: Option<PathBuf>,
        /// Translate the extracted AWL slice's German STL mnemonics: english
        #[arg(long, value_name = "LANGUAGE", requires = "extract")]
        mnemonics: Option<String>,
        /// The zone of the PC that wrote the project, as an offset from UTC (+3, -8, +5:30): a source never saved
        /// in the editor has only its creation time, kept in UTC, while block times are that PC's local time.
        /// Default: this PC's zone at that date
        #[arg(long, value_name = "HOURS", allow_hyphen_values = true, value_parser = project::sources::parse_offset)]
        utc_offset: Option<i32>,
    },
    /// STEP 7's time stamp conflicts of the program: the blocks STEP 7 shows a conflict for when opened
    ///
    /// From the project's files alone (no STEP 7), by the rules of "Programming with STEP 7" (15.2-15.6), on the
    /// stamps of each block's code subblock (a UDT's text subblock): a called FC or FB whose interface stamp
    /// is more recent than the caller's code stamp (call), an FB more recent than its instance DB (instance), an
    /// FB held as a multi-instance more recent than the FB holding it (multi-instance), a UDT more recent than a
    /// block whose declarations use it or a DB derived from it (udt); the last three compare interface stamps.
    /// Equal stamps are no conflict. A write into STEP 7 that changes an interface leaves such conflicts until
    /// each user is opened and saved. One line per conflict: the user, the kind and the block used, both stamps;
    /// then a total with the blocks to open and what was not checked (calls of SFCs and SFBs, blocks the program
    /// lacks, blocks without a stamp). Exit 1 when there is a conflict
    Stamps {
        /// Project directory (holding the .s7p file) or a .sclb
        project: PathBuf,
        /// Block folder id of the program, as listed by `project folders` (the only live folder with blocks by default)
        #[arg(long)]
        folder: Option<String>,
        /// Print JSON instead of text: conflicts (user, used, kind, user_stamp, user_time, used_time), open,
        /// checked, system, missing, unstamped, folder
        #[arg(long)]
        json: bool,
    },
    /// Decode every block of a folder and compare it with STEP 7's generated sources
    Verify {
        /// Project directory (holding the .s7p file) or a .sclb
        project: PathBuf,
        /// Block folder id as listed by `project folders`
        #[arg(long)]
        folder: String,
        /// STEP 7 generated sources: one .awl file or a directory of .awl files
        #[arg(long)]
        oracle: PathBuf,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
        /// Show first-mismatch byte windows and oracle lines
        #[arg(long)]
        explain: bool,
        /// Filter blocks by BLKLANG value
        #[arg(long)]
        language: Option<u32>,
        /// Render absolute operands, without project symbols
        #[arg(long)]
        raw: bool,
        #[arg(long, value_name = "FOLDER|PROJECT[:FOLDER]", help = NAMES_FROM_HELP)]
        names_from: Vec<String>,
    },
    /// Write the STEP 7 project folder a .sclb keeps into a new folder, byte for byte
    ///
    /// The project folder as `sclbench import` read it: the state the lift, the names and the builds of the .sclb
    /// were made on, not the live folder (it may have changed since, and a folder open in SIMATIC Manager may be
    /// copied half written). The working copy a build is first written into is made from it (the original
    /// project is never written into); STEP 7 then takes it into its list with File > Open (or Projects.Add),
    /// under the name of the folder. DIR must not exist or be an empty folder: nothing is written over. A
    /// .sclb without a kept project folder is refused with the reason. One line: the folder, the files and
    /// bytes written, the folder it was imported from
    Restore {
        /// The .sclb
        project: PathBuf,
        /// The new project folder (`Plant_R`, say): absent or empty
        dir: PathBuf,
        /// Print JSON instead of text: dir, files, bytes, imported_from, imported_at
        #[arg(long)]
        json: bool,
    },
}

/// What `--names-from` takes, for every command that has it.
const NAMES_FROM_HELP: &str = "Name blocks that keep no declaration text (an upload) from the offline block of the same kind and number whose interface matches \
(equal records, or equal decoded layout: the same pad and DB encoding rules as verify), or for an FC/FB of another number whose unique code and equal interface match \
(a moved pair: only the names are laid over the upload's own interface, its text, comments, initial values and header stay its own; labels cross only with equal code, networks and a valid donor stamp). \
Repeatable on `project stl`, `project lift` and `project verify`: Exact beats Moved beats InterfaceOnly, earlier donor wins a tie, an instance DB follows its FB's donor, duplicates and missing donors are refused. \
FOLDER: a block folder id of this project; PROJECT: another project's folder or .sclb (its only block folder), PROJECT:FOLDER for one of several. A block whose code differs \
gets the names too, as the interface is what they refer to. `names-from` uses the same rule and also proposes differing offline symbol-table names under SYMBOLS (its I/Q/PI/PQ wiring only with --with-io)";
