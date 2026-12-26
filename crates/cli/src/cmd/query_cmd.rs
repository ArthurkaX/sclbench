use sclbench_cli::{exit::Failure, naming, project};
use std::path::PathBuf;

#[derive(clap::Args)]
/// List the variables of an FC or FB, or the members of a global DB, with their uses
///
/// List the variables of an FC or FB, or the members of a global DB: positional name (what names refer to), section, name shown, type, proposals waiting. For an FC or FB also how often its own code reads and writes each variable, then other code: blocks through the FB's instance DBs, and the FBs holding it as a multi-instance with the users of their instance DBs (`r3 w1`; `r3+ w1+` at least that many, as code reaching variables by address may touch it; `-` not known or not held by an instance); `unused` when no code names it, a member of it or the STRUCT it is in. For a DB's members the counts are of the blocks using the DB (own `-`), and after them the blocks that write, read or may touch each (`writers FC2`, `readers FB10, FB12`, `maybe FC7`: an address computed, the DB passed whole)
pub struct Vars {
    /// A .sclb, or a STEP 7 project directory (no names then)
    project: PathBuf,
    /// Block names such as FB105, or a range FB10-FB20 (the blocks of it that exist); over several blocks every line starts with its block and a JSON record has a `block`
    #[arg(required = true)]
    block: Vec<String>,
    /// Block folder id; defaults to the only live folder with blocks, needed when several live folders have blocks
    #[arg(long)]
    folder: Option<String>,
    /// Print JSON instead of text
    #[arg(long)]
    json: bool,
    /// Show the proposals waiting as names, as if accepted (as `context` and `grep` have it)
    #[arg(long)]
    proposed: bool,
    /// Only the variables with no name and no proposal waiting, what is left to name (a proposal counts as a name)
    #[arg(long)]
    unnamed: bool,
    /// Only the members down to this depth (1: the variables, 2: their members too); a STRUCT or ARRAY cut there says how many members it holds below
    #[arg(long, value_name = "N")]
    depth: Option<usize>,
    /// Only this variable and its members (positional or shown path; repeatable); --depth still counts from the top
    #[arg(long, value_name = "NAME", value_delimiter = ',')]
    var: Vec<String>,
}

impl Vars {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            block,
            folder,
            json,
            proposed,
            unnamed,
            depth,
            var,
        } = self;
        naming::vars(
            &project,
            folder.as_deref(),
            &block,
            &naming::VarsAsk {
                json,
                depth,
                under: &var,
                proposed,
                unnamed,
            },
        )
    }
}

#[derive(clap::Args)]
/// What an agent reads before naming a block's variables
///
/// The variables, the proposals waiting, every call of the block with instance and actuals (lifted SCL, or the STL's CALL marked `(from STL)`, an absolute DB address with the member at it; a `UC FC n` reads its parameter list's absolute actuals, another `UC`/`CC` with parameters says `actuals unknown`; an FB run with a BLOCK_DB formal of its caller as instance shows what the caller's callers pass for it, `#dbp = DB 12 (OB1)`), a `passed` line per caller for a formal with members (what is passed, and the caller's instance DBs when it is a static), and the code (lifted SCL, or STL when it does not lift). `context plant.sclb SYMBOLS M10.3`: a symbol, its proposals and the lines of each lifted block that uses it. A `use` line ends with the statements around it (`in CASE #x OF 5: | FOR #i := 1 TO 20 DO | IF #a .. ELSE`); consecutive use lines of a block inside the same statements follow a `within\tBLOCK\tCHAIN` line and end with `in …` and the statements below it only (--json keeps every chain whole)
pub struct Context {
    /// The .sclb or the project folder
    project: PathBuf,
    /// Block name such as FB105, or SYMBOLS
    block: String,
    /// With SYMBOLS: the address or block (M10.3, PIW256, DB15, FB315)
    symbol: Option<String>,
    /// Block folder id; defaults to the only live folder with blocks, needed when several live folders have blocks
    #[arg(long)]
    folder: Option<String>,
    /// Print JSON instead of text
    #[arg(long)]
    json: bool,
    /// Show the proposals waiting in the code and the variables as if accepted, to read them in place
    #[arg(long)]
    proposed: bool,
    /// Print only these kinds of lines (comma list): header (header, refusal), vars, proposed, callers, passed, uses (use, within, stl), instances, values, code, hmi
    #[arg(long, value_enum, value_delimiter = ',', value_name = "SECTIONS")]
    only: Vec<project::context_filter::Section>,
    /// Only this variable and its members (positional or shown path: STAT2 gives STAT2 and STAT2.STAT5, not STAT21; repeatable): its var, proposed and value lines, the actuals given it (the others are `…`), the passed lines of it as a formal, the use lines naming it as a member of the DB or instance, and for an FC or FB the lines of its code naming it, numbered as the whole code prints; a DB's declaration is left out
    #[arg(long, value_name = "NAME", value_delimiter = ',')]
    var: Vec<String>,
    /// How many value lines a DB gets: a number, or all
    #[arg(long, default_value = "40", value_name = "N|all")]
    values: project::context_filter::Shown,
    /// Only these STL networks of the code (1-based: 3, 3-7, 5-, 1,3-5); the `code` line tells how many networks there are
    #[arg(long, value_name = "RANGE", conflicts_with_all = ["var", "lines"])]
    networks: Option<project::context_filter::Ranges>,
    /// Only these lines of the code, numbered from 1 (1-200, 201-400, 401-, 10,20-30); the `code` line tells how many lines there are
    #[arg(long, value_name = "RANGE", conflicts_with_all = ["var", "networks"])]
    lines: Option<project::context_filter::Ranges>,
}

impl Context {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            block,
            symbol,
            folder,
            json,
            proposed,
            only,
            var,
            values,
            networks,
            lines,
        } = self;
        let ask = project::context::Ask {
            folder: folder.as_deref(),
            json,
            proposed,
        };
        let filter = project::context_filter::Filter {
            only,
            vars: var,
            values,
            networks,
            lines,
        };
        match symbol {
            Some(symbol) => project::context::symbol(&project, &block, &symbol, ask, &filter),
            None => project::context::run(&project, &block, ask, &filter),
        }
    }
}

#[derive(clap::Args)]
/// Search the code an agent reads with a regular expression
///
/// Rust regex syntax, over the lifted SCL of every FC and FB that lifts and the STL of every other block (a DB's or UDT's source), under the names shown, the STL with its DB-member comments (`L DB15.DBW 6  // DB15.speed`): the texts `context` and the view show. One `BLOCK<TAB>LINE<TAB>TEXT` line per matching line, LINE counted from 1 in that text (the view's file of the block); exit 1 when no line matches. `grep plant.sclb 'DB15\.DBW 6|"Recipe"\.speed'` finds the readers of a member, `grep plant.sclb 'FB10\(|CALL FB 10'` the calls
pub struct Grep {
    /// The .sclb or the project folder
    project: PathBuf,
    /// The regular expression, matched against each line
    pattern: String,
    /// Block folder id; defaults to the only live folder with blocks, needed when several live folders have blocks
    #[arg(long)]
    folder: Option<String>,
    /// Only the lifted SCL: blocks that do not lift are left out
    #[arg(long)]
    scl: bool,
    /// The STL of every block, lifted or not (nothing is lifted, so it is fast): absolute addresses and DB-member comments of lifted blocks too
    #[arg(long, conflicts_with = "scl")]
    stl: bool,
    /// Only these blocks (repeatable or a comma list: FB10,FC7)
    #[arg(long, value_name = "BLOCK", value_delimiter = ',')]
    block: Vec<String>,
    /// Ignore case
    #[arg(short = 'i', long)]
    ignore_case: bool,
    /// Per block the number of matching lines (`BLOCK<TAB>N`) instead of the lines
    #[arg(long)]
    count: bool,
    /// Print JSON instead of text
    #[arg(long)]
    json: bool,
    /// Search the code with the proposals waiting as if accepted
    #[arg(long)]
    proposed: bool,
}

impl Grep {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            pattern,
            folder,
            scl,
            stl,
            block,
            ignore_case,
            count,
            json,
            proposed,
        } = self;
        project::grep::run(
            &project,
            &pattern,
            &project::grep::Ask {
                folder: folder.as_deref(),
                reading: match (scl, stl) {
                    (true, _) => project::view::Reading::Scl,
                    (_, true) => project::view::Reading::Stl,
                    _ => project::view::Reading::Code,
                },
                blocks: &block,
                ignore_case,
                count,
                json,
                proposed,
            },
        )
    }
}

#[derive(clap::Args)]
/// The member of a DB at an absolute address
///
/// `DB15.DBW 6`, `DB15.DBX 2.3`, `DB15.DBB 4`, `DB15.DBD 8`: its path under the names shown, its positional path and type, the multi-instance it lies in; or that the address is part of a larger member, spans several, is padding or lies past the end of the DB
pub struct Addr {
    /// The .sclb or the project folder
    project: PathBuf,
    /// The addresses, with or without the space: DB15.DBW 6 DB15.DBX2.3 (SCL's DB15.DX[2, 3] too); several in one call answer one after the other
    #[arg(required = true, num_args = 1..)]
    address: Vec<String>,
    /// Block folder id; defaults to the only live folder with blocks, needed when several live folders have blocks
    #[arg(long)]
    folder: Option<String>,
    /// Print JSON instead of text
    #[arg(long)]
    json: bool,
    /// Show the members under the proposals waiting as if accepted
    #[arg(long)]
    proposed: bool,
}

impl Addr {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            address,
            folder,
            json,
            proposed,
        } = self;
        project::addr::run(
            &project,
            &address,
            project::context::Ask {
                folder: folder.as_deref(),
                json,
                proposed,
            },
        )
    }
}

#[derive(clap::Args)]
/// List the program's symbols: addresses, timers, counters and blocks
///
/// List the program's symbols: the I/Q/M/PI/PQ addresses, timers, counters its code uses or its symbol table names and every FC, FB and DB of the program (`unused` when no code calls or opens it), with the name shown and the blocks using each. `--unnamed` lists what remains under its address with no proposal waiting; `--waiting` lists the symbols with a proposal waiting. A symbol is renamed as a variable of the block SYMBOLS: `sclbench rename plant.sclb SYMBOLS M10.3 pump_on`
pub struct Symbols {
    /// The .sclb or the project folder
    project: PathBuf,
    /// Block folder id; defaults to the only live folder with blocks, needed when several live folders have blocks
    #[arg(long)]
    folder: Option<String>,
    /// Only the symbols still shown under their address and with no proposal waiting
    #[arg(long)]
    unnamed: bool,
    /// Only the symbols shown under a name
    #[arg(long, conflicts_with = "unnamed")]
    named: bool,
    /// Only the symbols with a proposal waiting
    #[arg(long, conflicts_with_all = ["unnamed", "named"])]
    waiting: bool,
    /// Only the symbols these blocks use, and the blocks themselves (repeatable or a comma list: FB10,FC7)
    #[arg(long, value_name = "BLOCK", value_delimiter = ',')]
    block: Vec<String>,
    /// Print JSON instead of text
    #[arg(long)]
    json: bool,
}

impl Symbols {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            folder,
            unnamed,
            named,
            waiting,
            block,
            json,
        } = self;
        naming::symbols::run(
            &project,
            &naming::symbols::Request {
                folder: folder.as_deref(),
                unnamed,
                named,
                waiting,
                blocks: &block,
                json,
            },
        )
    }
}
