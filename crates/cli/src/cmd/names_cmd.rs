use sclbench_cli::{exit::Failure, naming, project};
use std::path::PathBuf;

#[derive(clap::Args)]
/// Propose one name for a variable, a DB member or a symbol, checked
///
/// Propose a name for a variable of an FC or FB, a member of its STRUCTs, a member of a global DB or a symbol of the program (checked: an S7-SCL identifier of up to 24 characters, no keyword, no address such as M10, unique in the block, the STRUCT or the symbol table; an I/Q/M/PI/PQ, timer or counter symbol, which the sources quote, takes any printable ASCII text of up to 24 characters without `"`, as an IO list writes its tags); only the name changes, never the logic
pub struct Rename {
    /// The .sclb
    project: PathBuf,
    /// Block name such as FB105, or SYMBOLS for the program's symbols
    block: String,
    /// The variable: its positional name (STAT3, IO2.IO6), the name shown now, or a symbol's address (M10.3, FB315)
    var: String,
    /// The new name
    name: String,
    /// Block folder id; defaults to the only live folder with blocks, needed when several live folders have blocks
    #[arg(long)]
    folder: Option<String>,
    /// Why this name: the evidence, for the one who decides
    #[arg(long, default_value = "")]
    why: String,
    /// A comment for the variable
    #[arg(long, default_value = "")]
    comment: String,
    /// A symbol's data type, as the symbol table gives it: INT, S5TIME or DATE for a memory word, DINT, REAL or TIME for a double word, CHAR for a byte. The lifted SCL and a build then read the address as that type (`speed := 50` for an INT, not `INT_TO_WORD(50)`); the name it has already with --type changes only the type
    #[arg(long = "type", value_name = "TYPE")]
    data_type: Option<String>,
    /// Give the name as the user, taken at once instead of proposed
    #[arg(long)]
    accept: bool,
}

impl Rename {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            block,
            var,
            name,
            folder,
            why,
            comment,
            data_type,
            accept,
        } = self;
        project::export::follow(
            &project,
            naming::rename(
                &project,
                &naming::Rename {
                    folder: folder.as_deref(),
                    block: &block,
                    var: &var,
                    name: &name,
                    comment: &comment,
                    why: &why,
                    data_type: data_type.as_deref(),
                    accept,
                },
            ),
        )
    }
}

#[derive(clap::Args)]
/// Propose names for many variables from a JSON file, or copy them from a block declared alike
#[command(group(clap::ArgGroup::new("input").required(true).args(["file", "like"])))]
pub struct Propose {
    /// The .sclb
    project: PathBuf,
    /// The JSON file, or - for stdin
    #[arg(long)]
    file: Option<PathBuf>,
    /// Copy the names of SOURCE to TARGET: two FBs, FCs or DBs declared alike, two STRUCTs laid out alike (DB40.STAT1, FB10.IO4: members of the same types in the same order and nesting, array bounds included, whatever section holds each STRUCT), or two sibling ranges laid out alike (DB26.STAT0..STAT13); INDEX.md of `export` lists the STRUCTs laid out alike ("Same layouts")
    #[arg(long, num_args = 2, value_names = ["SOURCE", "TARGET"])]
    like: Option<Vec<String>>,
    /// With --like: replace substring FROM with TO in each copied name and comment (e.g. --sub Bay1 Bay2)
    #[arg(long, num_args = 2, value_names = ["FROM", "TO"], requires = "like")]
    sub: Option<Vec<String>>,
    /// Block folder id for entries without one; defaults to the only live folder with blocks, needed when several live folders have blocks
    #[arg(long)]
    folder: Option<String>,
    /// Print only the refused entries, the warnings and notes, and the summary
    #[arg(long)]
    quiet: bool,
    /// Print only the refused entries and the summary (which counts the entries without a why and those beside earlier proposals); a batch of many names then prints what needs fixing and one line more
    #[arg(long)]
    refused: bool,
    /// With --file: an entry for a variable with an agent's proposal waiting takes its place; the earlier one is withdrawn (status withdrawn, superseded by the new id). Without it the entry is proposed beside it, with a `note` line naming the earlier id
    #[arg(long, requires = "file")]
    replace: bool,
    /// Check every entry (of --file, or copied by --like) as a real run does and print the refusals, warnings and notes and the summary (`ok` lines unless --quiet or --refused; warnings and notes unless --refused), storing nothing; exit 1 when any entry is refused
    #[arg(long)]
    dry_run: bool,
}

impl Propose {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            file,
            like,
            sub,
            folder,
            quiet,
            refused,
            replace,
            dry_run,
        } = self;
        match (file, like.as_deref()) {
            (_, Some([source, target])) => {
                let sub = match sub.as_deref() {
                    Some([from, to]) => Some(naming::like::Sub { from, to }),
                    _ => None,
                };
                let done = naming::like::run(
                    &project,
                    source,
                    target,
                    naming::like::Options {
                        folder: folder.as_deref(),
                        output: naming::propose::Output::of(quiet, refused),
                        sub,
                        dry_run,
                    },
                );
                // a dry run stores nothing, so there is nothing to draw
                match dry_run {
                    true => done,
                    false => project::export::follow(&project, done),
                }
            }
            (Some(file), _) => {
                let done = naming::propose::run(
                    &project,
                    &file,
                    folder.as_deref(),
                    naming::propose::Batch {
                        output: naming::propose::Output::of(quiet, refused),
                        replace,
                        dry_run,
                    },
                );
                // a dry run stores nothing, so there is nothing to draw
                match dry_run {
                    true => done,
                    false => project::export::follow(&project, done),
                }
            }
            // clap requires one of them, and --like takes two values
            _ => Err(Failure::input(
                "propose takes --file or --like SOURCE TARGET",
            )),
        }
    }
}

#[derive(clap::Args)]
/// Name variables, DB members and symbols with a language model
#[command(after_help = sclbench_cli::naming::llm::config::FORMAT)]
pub struct Name {
    /// The .sclb
    project: PathBuf,
    /// Only these blocks (FB10, DB5, SYMBOLS); default every block with something to name
    block: Vec<String>,
    /// The model (default: `model` of llm.toml)
    #[arg(long)]
    model: Option<String>,
    /// Requests at once (default: `jobs` of llm.toml)
    #[arg(long)]
    jobs: Option<usize>,
    /// The settings file (default ~/.config/sclbench/llm.toml, Windows %APPDATA%\sclbench\llm.toml)
    #[arg(long)]
    config: Option<PathBuf>,
    /// Block folder id; default every folder
    #[arg(long)]
    folder: Option<String>,
    /// The agent mode: the folder `sclbench export` made, read with tools by the model
    #[arg(long, value_name = "DIR")]
    agent: Option<PathBuf>,
    /// One request per unit with `context --json` (the default; stated for clarity)
    #[arg(long, conflicts_with = "agent")]
    single: bool,
    /// The most turns of a small unit's agent conversation: a unit gets one more turn per 3 variables to name, up to 80 (or this value when larger); a unit that ends at its limit with variables left runs once more in a fresh conversation over those (not in a dry run)
    #[arg(long, default_value_t = 30, requires = "agent")]
    max_turns: usize,
    /// Check everything as a real run does and print the names, store and record nothing (the callers' contexts then lack the names of the wave before)
    #[arg(long)]
    dry_run: bool,
    /// A name takes the place of the agent's or the model's proposal waiting for the variable, which is withdrawn (superseded); the model then sees the variable as it was before them
    #[arg(long)]
    replace: bool,
    /// Ask the model again even where the cache holds the answer
    #[arg(long)]
    no_cache: bool,
    /// Print the result as JSON
    #[arg(long)]
    json: bool,
}

impl Name {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            block,
            model,
            jobs,
            config,
            folder,
            agent,
            single: _,
            max_turns,
            dry_run,
            replace,
            no_cache,
            json,
        } = self;
        naming::llm::run(
            &project,
            &naming::llm::Ask {
                blocks: &block,
                folder: folder.as_deref(),
                config: config.as_deref(),
                model: model.as_deref(),
                jobs,
                dry_run,
                replace,
                no_cache,
                json,
                agent: agent.as_deref(),
                max_turns,
            },
        )
    }
}

#[derive(clap::Args)]
/// List the names of a .sclb by status
///
/// List the names of a .sclb: proposed, accepted, rejected, replaced (accepted until another name was), withdrawn (taken back undecided, `superseded by #id` when a newer proposal took its place)
pub struct Names {
    /// The .sclb
    project: PathBuf,
    /// Only names with this status
    #[arg(long, value_enum)]
    status: Option<Status>,
    /// Only names of this source: `user` (given by you), `agent` (an agent's script or a person's file through `propose`), `llm` (`sclbench name`), `io-truth` (the IO list), `offline` (`names-from`, the plant's offline project), `hmi` (`hmi propose`, the panel's tag names); repeatable or a comma list
    #[arg(long, value_enum, value_delimiter = ',', value_name = "SOURCE")]
    source: Vec<Source>,
    /// Only the names of these blocks (repeatable or a comma list: FB10,SYMBOLS)
    #[arg(long, value_name = "BLOCK", value_delimiter = ',')]
    block: Vec<String>,
    /// Only the names of these variables and their members: a positional path (STAT2 gives STAT2.STAT5, not STAT21) or a symbol's address (M10.3, DB15); repeatable or a comma list
    #[arg(long, value_name = "VAR", value_delimiter = ',')]
    var: Vec<String>,
    /// Only the names of this block folder
    #[arg(long)]
    folder: Option<String>,
    /// Print JSON instead of text
    #[arg(long)]
    json: bool,
}

impl Names {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            status,
            source,
            block,
            var,
            folder,
            json,
        } = self;
        naming::names(
            &project,
            &naming::NamesAsk {
                status: status.map(Into::into),
                sources: &source.iter().map(|s| (*s).into()).collect::<Vec<_>>(),
                blocks: &block,
                vars: &var,
                folder: folder.as_deref(),
                json,
            },
        )
    }
}

#[derive(clap::Args)]
/// Propose the names of the plant's own offline project for the blocks whose interface matches
///
/// Every block of the .sclb that has an offline donor gets each variable's offline declaration name and comment as a proposal, source `offline`. The best donor is chosen first: the same kind and number with a nonempty equal interface and the same nonempty code (exact); else an FC or FB of another number whose unique nonempty code (other than a single BE) and equal local data length match, with the same interface after each side's own number is ignored (moved); else the same kind and number with an equal interface under the old rules. A moved pair names the upload block under its own number, says `code equal, donor block FB57` in the why, and prints one `FB54 ← FB57 (LABEL), code and interface equal` pair line (JSON `pairs`; only moved pairs get one); block symbols of either end of a moved pair are left out of `SYMBOLS`. Variables that already carry a name or a waiting proposal are left alone. Symbols of the offline symbol table that name an address differently are proposed under `SYMBOLS` with the why `donor symbol table`; its I/Q/PI/PQ wiring is left out by default (another plant's wiring is no evidence) and proposed with `--with-io` (an invalid symbol name is refused by the normal checks). Proposed, not accepted: the offline declaration is evidence of the authors' intent, and the reviewer decides whether the variable it declares is the one the upload's code handles (a block whose code differs gets its names too, the why saying `interface equal, code differs`). With several OFFLINE projects each works on its own and one donor gives a block all its names: exact beats moved beats interface only, and an earlier donor in the command wins a tie; a donor without usable text or with only positional names does not take part. An instance DB follows the donor chosen for its FB if that donor named the DB. Symbols choose one address at a time, first donor first, except that a symbol naming a block follows the block's chosen donor when that donor names the block too. Another donor's different name at the same match class is reported as an `also` line (block, variable, other name, donor) and in JSON `alternatives`; a weaker class donor's different name is not shown. The why, pair lines and block lines carry the label of the donor that gave the name. The same donor twice (same resolved path and folder) and `--layout` with several donors are refused before any write, and a donor that does not open refuses the whole command. `--layout` matches DB members by offsets/types instead of the interface; `--block` narrows blocks. A second run stores nothing; refused names are listed with reasons. Prints one line per used moved pair, one line per block and the counts
pub struct NamesFrom {
    /// The .sclb whose name layer takes the names
    project: PathBuf,
    /// The offline projects: a block folder id of this project, or a project folder or .sclb (PROJECT, PROJECT:FOLDER); several are merged block by block
    #[arg(value_name = "OFFLINE", required = true)]
    offline: Vec<String>,
    /// Block folder id of the .sclb; defaults to the only live folder with blocks, needed when several live folders have blocks
    #[arg(long)]
    folder: Option<String>,
    /// Only these blocks (repeatable or a comma list: DB4); default every block
    #[arg(long, value_name = "BLOCK", value_delimiter = ',')]
    block: Vec<String>,
    /// Match a donor's DB members by offsets and types rather than by an equal interface (a backup before a take whose structure the CPU's layout replaced)
    #[arg(long)]
    layout: bool,
    /// Also propose the donor symbol table's I/Q/PI/PQ symbols (another plant's wiring is no evidence, so omitted by default)
    #[arg(long)]
    with_io: bool,
    /// Report what would be proposed and change nothing
    #[arg(long)]
    dry_run: bool,
    /// Print JSON instead of text
    #[arg(long)]
    json: bool,
}

impl NamesFrom {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            offline,
            folder,
            block,
            layout,
            with_io,
            dry_run,
            json,
        } = self;
        let done = naming::offline::run(&naming::offline::Request {
            project: &project,
            offline: &offline,
            folder: folder.as_deref(),
            blocks: &block,
            layout,
            with_io,
            dry_run,
            json,
        });
        match (dry_run, done) {
            (true, done) => done,
            (false, Ok(done)) => project::export::follow(&project, Ok(done)),
            (false, Err(failure)) => Err(failure),
        }
    }
}

#[derive(clap::Args)]
/// Propose the names of a backup DB for a taken global DB's positional members
///
/// After "Take from CPU" replaced a global DB by the CPU's positional layout (STAT0, ...), list the names of the backup DB whose members match the taken layout by address and type within paired STRUCTs. Matches up to the first structural difference are sure; later matches are unsure and unticked. Listing writes nothing; writing needs --expect HASH and --all-sure or --take PATH. The chosen names go into the .sclb as the block's next text edit; nothing touches STEP 7 or the CPU
pub struct TakeNames {
    /// The .sclb
    project: PathBuf,
    /// The global DB block (DB130)
    block: String,
    /// The backup the take made: a project folder or .sclb, PATH:FOLDER
    #[arg(long)]
    backup: Option<String>,
    /// Block folder id; defaults to the only live folder with blocks, needed when several live folders have blocks
    #[arg(long)]
    folder: Option<String>,
    /// The generated source read from this build, as `edit --from --build`
    #[arg(long)]
    build: Option<PathBuf>,
    /// The sync folder file holding this block's source, updated with the edit
    #[arg(long)]
    sync_file: Option<PathBuf>,
    /// Take every sure match
    #[arg(long)]
    all_sure: bool,
    /// Take this member path (full path, STAT0.STAT1); repeatable
    #[arg(long = "take", value_name = "PATH")]
    take: Vec<String>,
    /// The text_hash of the list, required to write
    #[arg(long)]
    expect: Option<String>,
    /// Write although other sources name these members by their positional path
    #[arg(long)]
    allow_callers: bool,
    /// Accepted for compatibility; listing is the default and writes nothing
    #[arg(long)]
    dry_run: bool,
    /// Print JSON instead of text
    #[arg(long)]
    json: bool,
}

impl TakeNames {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            block,
            backup,
            folder,
            build,
            sync_file,
            all_sure,
            take,
            expect,
            allow_callers,
            dry_run,
            json,
        } = self;
        project::edit::take_names::run(&project::edit::take_names::Request {
            project: &project,
            block: &block,
            backup: backup.as_deref(),
            folder: folder.as_deref(),
            build: build.as_deref(),
            sync_file: sync_file.as_deref(),
            json,
            dry_run,
            all_sure,
            takes: &take,
            expect: expect.as_deref(),
            allow_callers,
        })
    }
}

/// Filters `accept` / `reject` use to select the proposals still waiting;
/// every filter given applies (AND), several values of one filter are any
/// of them (OR).
#[derive(clap::Args)]
struct DecideFilter {
    /// Only proposals of this source: user, agent, llm, io-truth, offline, hmi; repeatable or a comma list
    #[arg(long, value_enum, value_delimiter = ',', value_name = "SOURCE")]
    source: Vec<Source>,
    /// Only proposals of these blocks (repeatable or a comma list: FB5,SYMBOLS)
    #[arg(long, value_name = "BLOCK", value_delimiter = ',')]
    block: Vec<String>,
    /// Only proposals whose why is of this class: code_equal (offline code equal), interface_equal (interface equal, code differs), layout_equal (same offsets and types), donor_symbol_table, io_list, panel_tag, like, other, none; repeatable or a comma list
    #[arg(long = "why-class", value_name = "CLASS", value_delimiter = ',')]
    why_class: Vec<String>,
    /// Only proposals of this variable kind: a symbol area (I, Q, M, PI, PQ, T, C, IB, IW, ID, QB, QW, QD, ...; I also matches IB/IW/ID, Q QB/QW/QD) or a block section (IN, OUT, STAT, TEMP, RET_VAL); repeatable or a comma list: I,Q
    #[arg(long = "var-kind", value_name = "KIND", value_delimiter = ',')]
    var_kind: Vec<String>,
    /// Select every proposal still waiting (filters, when given, still narrow it)
    #[arg(long = "all-waiting")]
    all_waiting: bool,
    /// Print the count and a sample of the proposals selected, changing nothing
    #[arg(long = "dry-run")]
    dry_run: bool,
}

impl DecideFilter {
    fn run(self, project: PathBuf, ids: Vec<i64>, accept: bool) -> Result<(), Failure> {
        let sources: Vec<sclbench_db::NameSource> =
            self.source.iter().map(|source| (*source).into()).collect();
        let query = naming::DecideQuery {
            ids: &ids,
            sources: &sources,
            blocks: &self.block,
            why_classes: &self.why_class,
            var_kinds: &self.var_kind,
            all_waiting: self.all_waiting,
            dry_run: self.dry_run,
        };
        let done = naming::decide_query(&project, accept, &query);
        match self.dry_run {
            true => done,
            false => project::export::follow(&project, done),
        }
    }
}

#[derive(clap::Args)]
/// Merge a taken STL FB/FC source with the names and comments of its backup
///
/// Builds one AWL source: the present block's code and initial values with the
/// backup's member names, member comments, title, network titles and line
/// comments (only on equal code lines). Writes nothing into any project.
pub struct CodeNames {
    /// The STEP 7 project folder or .sclb
    project: PathBuf,
    /// The taken STL block (FB20, FC7, OB1)
    block: String,
    /// The backup the take made: a project folder or .sclb, PATH:FOLDER
    #[arg(long)]
    backup: String,
    /// Block folder id; defaults to the only live folder with blocks
    #[arg(long)]
    folder: Option<String>,
    /// Print JSON (merged source and what comes back) instead of the source
    #[arg(long)]
    json: bool,
}

impl CodeNames {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            block,
            backup,
            folder,
            json,
        } = self;
        let merged = project::code_names::merged(&project::code_names::Request {
            project: &project,
            block: &block,
            backup: &backup,
            folder: folder.as_deref(),
        })?;
        if json {
            let doc = project::code_names::json(&merged);
            println!(
                "{}",
                serde_json::to_string_pretty(&doc).map_err(|e| Failure::input(e.to_string()))?
            );
        } else {
            print!("{}", merged.source);
        }
        Ok(())
    }
}

#[derive(clap::Args)]
/// Accept proposed names by id or by a query (the name a variable had is replaced)
///
/// With ids: decides those proposals, all or none, in one transaction. Without ids: selects every proposal still waiting that matches all the given filters (--source, --block, --why-class, --var-kind, or --all-waiting for all of them), and decides them in one transaction too. The same query run again continues with what is still waiting. --dry-run prints the count and a sample and changes nothing.
pub struct Accept {
    /// The .sclb
    project: PathBuf,
    /// Proposal ids; without them, select by the filters
    #[arg(value_name = "ID")]
    ids: Vec<i64>,
    #[command(flatten)]
    filter: DecideFilter,
}

impl Accept {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            ids,
            filter,
        } = self;
        filter.run(project, ids, true)
    }
}

#[derive(clap::Args)]
/// Reject proposed names by id or by a query
///
/// With ids: decides those proposals, all or none, in one transaction. Without ids: selects every proposal still waiting that matches all the given filters (--source, --block, --why-class, --var-kind, or --all-waiting for all of them), and decides them in one transaction too. The same query run again continues with what is still waiting. --dry-run prints the count and a sample and changes nothing.
pub struct Reject {
    /// The .sclb
    project: PathBuf,
    /// Proposal ids; without them, select by the filters
    #[arg(value_name = "ID")]
    ids: Vec<i64>,
    #[command(flatten)]
    filter: DecideFilter,
}

impl Reject {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            ids,
            filter,
        } = self;
        filter.run(project, ids, false)
    }
}

#[derive(clap::Args)]
/// Take proposals back by id before they are decided
///
/// Status withdrawn; a name accepted or rejected stays. All or none: one id that is no proposal waiting withdraws nothing. To correct a proposal, `propose --file F --replace` puts the new one in its place
pub struct Withdraw {
    /// The .sclb
    project: PathBuf,
    #[arg(required = true)]
    ids: Vec<i64>,
}

impl Withdraw {
    pub fn run(self) -> Result<(), Failure> {
        let Self { project, ids } = self;
        project::export::follow(&project, naming::withdraw(&project, &ids))
    }
}

#[derive(clap::Args)]
/// List the proposals waiting that today's name checks refuse, and take them back
///
/// List the proposals waiting that today's name checks refuse (made before a rule existed, or against a block that changed), with the reason; they are not applied by `build --proposed` or the preview. With --withdraw they are taken back (status withdrawn, in the history)
pub struct Recheck {
    /// The .sclb
    project: PathBuf,
    /// Withdraw the refused proposals
    #[arg(long)]
    withdraw: bool,
}

impl Recheck {
    pub fn run(self) -> Result<(), Failure> {
        let Self { project, withdraw } = self;
        let done = naming::recheck(&project, withdraw);
        match withdraw {
            true => project::export::follow(&project, done),
            false => done,
        }
    }
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Source {
    User,
    Agent,
    Llm,
    #[value(name = "io-truth")]
    IoTruth,
    Offline,
    Hmi,
}

impl From<Source> for sclbench_db::NameSource {
    fn from(source: Source) -> Self {
        match source {
            Source::User => Self::User,
            Source::Agent => Self::Agent,
            Source::Llm => Self::Llm,
            Source::IoTruth => Self::IoTruth,
            Source::Offline => Self::Offline,
            Source::Hmi => Self::Hmi,
        }
    }
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Status {
    Proposed,
    Accepted,
    Rejected,
    Replaced,
    Withdrawn,
}

impl From<Status> for sclbench_db::NameStatus {
    fn from(status: Status) -> Self {
        match status {
            Status::Proposed => Self::Proposed,
            Status::Accepted => Self::Accepted,
            Status::Rejected => Self::Rejected,
            Status::Replaced => Self::Replaced,
            Status::Withdrawn => Self::Withdrawn,
        }
    }
}
