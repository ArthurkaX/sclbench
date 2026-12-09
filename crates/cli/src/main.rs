//! The `sclbench` binary: parses the command line and dispatches to one
//! module per subcommand.

use clap::{Parser, Subcommand};
use sclbench_cli::{
    compare, docs, exit, exit::Failure, import, inspect, io, naming, project, report, status,
    view_apply,
};
use std::path::PathBuf;

#[derive(Parser)]
/// Read STEP 7 Classic projects and sources: decode MC7 block code to STL and check it against STEP 7's own generated sources.
#[command(
    name = "sclbench",
    version,
    after_help = "Exit codes:\n  0  the command completed without diagnostics\n  1  one or more files could not be read\n  2  invalid command or options, or parse diagnostics\n  3  `project lift`: the block cannot be lifted (the reason is on stderr)"
)]
struct Args {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    /// Keep a STEP 7 project folder whole in a sclbench project (.sclb), created when missing
    Import {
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
    },
    /// What a project holds and what is left to do, and the commands to run next
    ///
    /// Per program the variables of the FCs and FBs (`program` line) and the members of the global DBs (`dbs` line), each counted once in one class, as the export's INDEX.md counts them: positional (no name and no proposal the checks take: what is left to name), proposed (a proposal waiting), accepted, inherited (a member of a STRUCT passed whole to a formal, a multi-instance's or a callee's: S7-SCL calls it by that formal's member, so it is named there and a name of its own is refused), own (named by the project's own declarations, and an FC's RET_VAL). The `name layer` figures count rows of the layer (every block and the symbols), not variables. The originals are shown by kind and size; `--paths` adds where they were imported from.
    Status {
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
    },
    /// Write a self-contained HTML progress and demo report to one file
    ///
    /// Summary, filterable block table, per-block STL / anonymous SCL / named SCL viewer, pipeline results.
    Report {
        /// A .sclb, or a STEP 7 project directory
        project: PathBuf,
        /// Output HTML file path
        #[arg(long, value_name = "FILE.html")]
        out: PathBuf,
        /// Show the proposals waiting in the block table and lifted SCL as if accepted
        #[arg(long)]
        proposed: bool,
    },
    /// List the variables of an FC or FB, or the members of a global DB, with their uses
    ///
    /// List the variables of an FC or FB, or the members of a global DB: positional name (what names refer to), section, name shown, type, proposals waiting. For an FC or FB also how often its own code reads and writes each variable, then other code: blocks through the FB's instance DBs, and the FBs holding it as a multi-instance with the users of their instance DBs (`r3 w1`; `r3+ w1+` at least that many, as code reaching variables by address may touch it; `-` not known or not held by an instance); `unused` when no code names it, a member of it or the STRUCT it is in. For a DB's members the counts are of the blocks using the DB (own `-`), and after them the blocks that write, read or may touch each (`writers FC2`, `readers FB10, FB12`, `maybe FC7`: an address computed, the DB passed whole)
    Vars {
        /// A .sclb, or a STEP 7 project directory (no names then)
        project: PathBuf,
        /// Block names such as FB105, or a range FB10-FB20 (the blocks of it that exist); over several blocks every line starts with its block and a JSON record has a `block`
        #[arg(required = true)]
        block: Vec<String>,
        /// Block folder id; needed when the project has several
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
    },
    /// Propose one name for a variable, a DB member or a symbol, checked
    ///
    /// Propose a name for a variable of an FC or FB, a member of its STRUCTs, a member of a global DB or a symbol of the program (checked: an S7-SCL identifier of up to 24 characters, no keyword, no address such as M10, unique in the block, the STRUCT or the symbol table; an I/Q/M/PI/PQ, timer or counter symbol, which the sources quote, takes any printable ASCII text of up to 24 characters without `"`, as an IO list writes its tags); only the name changes, never the logic
    Rename {
        /// The .sclb
        project: PathBuf,
        /// Block name such as FB105, or SYMBOLS for the program's symbols
        block: String,
        /// The variable: its positional name (STAT3, IO2.IO6), the name shown now, or a symbol's address (M10.3, FB315)
        var: String,
        /// The new name
        name: String,
        /// Block folder id; needed when the project has several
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
    },
    /// Propose names for many variables from a JSON file, or copy them from a block declared alike
    #[command(group(clap::ArgGroup::new("input").required(true).args(["file", "like"])))]
    Propose {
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
        /// Block folder id for entries without one; needed when the project has several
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
    },
    /// Name variables, DB members and symbols with a language model
    #[command(after_help = sclbench_cli::naming::llm::config::FORMAT)]
    Name {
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
    },
    /// What an agent reads before naming a block's variables
    ///
    /// The variables, the proposals waiting, every call of the block with instance and actuals (lifted SCL, or the STL's CALL marked `(from STL)`, an absolute DB address with the member at it; a `UC FC n` reads its parameter list's absolute actuals, another `UC`/`CC` with parameters says `actuals unknown`; an FB run with a BLOCK_DB formal of its caller as instance shows what the caller's callers pass for it, `#dbp = DB 12 (OB1)`), a `passed` line per caller for a formal with members (what is passed, and the caller's instance DBs when it is a static), and the code (lifted SCL, or STL when it does not lift). `context plant.sclb SYMBOLS M10.3`: a symbol, its proposals and the lines of each lifted block that uses it. A `use` line ends with the statements around it (`in CASE #x OF 5: | FOR #i := 1 TO 20 DO | IF #a .. ELSE`); consecutive use lines of a block inside the same statements follow a `within\tBLOCK\tCHAIN` line and end with `in …` and the statements below it only (--json keeps every chain whole)
    Context {
        /// The .sclb or the project folder
        project: PathBuf,
        /// Block name such as FB105, or SYMBOLS
        block: String,
        /// With SYMBOLS: the address or block (M10.3, PIW256, DB15, FB315)
        symbol: Option<String>,
        /// Block folder id; needed when the project has several
        #[arg(long)]
        folder: Option<String>,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
        /// Show the proposals waiting in the code and the variables as if accepted, to read them in place
        #[arg(long)]
        proposed: bool,
        /// Print only these kinds of lines (comma list): header (header, refusal), vars, proposed, callers, passed, uses (use, within, stl), instances, values, code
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
    },
    /// Search the code an agent reads with a regular expression
    ///
    /// Rust regex syntax, over the lifted SCL of every FC and FB that lifts and the STL of every other block (a DB's or UDT's source), under the names shown, the STL with its DB-member comments (`L DB15.DBW 6  // DB15.speed`): the texts `context` and the view show. One `BLOCK<TAB>LINE<TAB>TEXT` line per matching line, LINE counted from 1 in that text (the view's file of the block); exit 1 when no line matches. `grep plant.sclb 'DB15\.DBW 6|"Recipe"\.speed'` finds the readers of a member, `grep plant.sclb 'FB10\(|CALL FB 10'` the calls
    Grep {
        /// The .sclb or the project folder
        project: PathBuf,
        /// The regular expression, matched against each line
        pattern: String,
        /// Block folder id; needed when the project has several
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
    },
    /// The member of a DB at an absolute address
    ///
    /// `DB15.DBW 6`, `DB15.DBX 2.3`, `DB15.DBB 4`, `DB15.DBD 8`: its path under the names shown, its positional path and type, the multi-instance it lies in; or that the address is part of a larger member, spans several, is padding or lies past the end of the DB
    Addr {
        /// The .sclb or the project folder
        project: PathBuf,
        /// The addresses, with or without the space: DB15.DBW 6 DB15.DBX2.3 (SCL's DB15.DX[2, 3] too); several in one call answer one after the other
        #[arg(required = true, num_args = 1..)]
        address: Vec<String>,
        /// Block folder id; needed when the project has several
        #[arg(long)]
        folder: Option<String>,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
        /// Show the members under the proposals waiting as if accepted
        #[arg(long)]
        proposed: bool,
    },
    /// Write the import sources of the recovered project for STEP 7
    ///
    /// One source per block into OUT/<plc>/ for each block folder: the lifted SCL of every FC and FB written in SCL that lifts (<type><number>_<symbol>.scl, under the accepted names, with their comments, an option line first), the sources of the DBs and UDTs with the layer's names (.awl, as the view shows them), the symbol table (Symbols.sdf) and order.txt, the order to compile them in (one BLOCK<TAB>FILE line per block: callee before caller, UDT before what uses it, FB before its instance DBs; BLOCK<TAB>copy for a block that does not lift, STL, LAD or an SCL block the lifter refuses, to be taken over as the project holds it; the layer's names of such a block are left out, as its copy keeps its own, and a `names` line says so). Every file is cp1252 with CRLF line ends. OUT is refused when it holds files but no record of a previous build
    Build {
        /// The .sclb or the project folder
        project: PathBuf,
        /// The build folder (default: build/ beside the .sclb)
        out: Option<PathBuf>,
        /// Only this block folder
        #[arg(long)]
        folder: Option<String>,
        /// Build with the proposals waiting as if accepted
        #[arg(long)]
        proposed: bool,
        /// The build imported before (OUT itself, say): <plc>/patch.txt is order.txt with every block that need not compile again as `copy`, for tools/step7/import_build.ps1 -OrderFile patch.txt over the project that import made. A block compiles again when its source is not the base's, when it failed in the base's import (BASE/<plc>/import.json, which vm import and import_build.ps1 leave), or it names one that compiles again (a caller, an instance DB, a user of a UDT)
        #[arg(long, value_name = "BASE")]
        patch: Option<PathBuf>,
        /// Write the build although an edit (`sclbench edit`) changes the interface copied blocks were compiled against: the parameters of an FB or FC a copied block calls (types and order of IN/OUT/IN_OUT, an FC's return type, a UDT of one), the members of a UDT a copied block names, the variables of a copied instance DB, the layout of an FB a copied FB holds as a multi-instance, the variables of a DB a copied block reads by address from where they move. Without it such a build is refused, nothing written; the import keeps those blocks as compiled, so change them in STEP 7 after it. A static added to an FB no copy holds, an initial value, a parameter renamed: no refusal
        #[arg(long)]
        allow_stale_callers: bool,
    },
    /// Keep the user's source of one block in the .sclb: maintenance after the closure
    ///
    /// The source a build writes for an FC or FB that lifts (its .scl) or for a DB or UDT built from source (its .awl), changed by the user (a comment, a constant, a line of code, an initial value) and kept as the block's new version: `build` writes it in place of the generated one, `build --patch BASE` compiles it and the blocks naming it. Each edit is a new row; the rows before it stay as the block's history, the originals as they are. Take the text from `--show` (or the build folder's file, cp1252 or UTF-8), change it, keep it with `--from`. The file must hold one block of the block's kind, named by number or as the generated source names it, ended, its declarations read, nothing outside it but blanks, `//` comments and an option line `{...}`; STEP 7 compiles it in the import, where a source that fails puts the original back. A block the build copies (not lifted, STL, an OB) has no source to edit and is refused. A build tells an edit made over another generated text than its own (a name accepted since, another lifter): the edit is built as stored, `--show-base` and `--show-generated` show the two. The generated text is what `build` writes, so by default the whole program is prepared and built as `build` does (every FC and FB lifted, a few seconds on a few hundred blocks); `--build DIR` reads it from a build of this .sclb already written instead (its order.txt and the block's file, unchanged since; no lift). Without BLOCK: the edits in force; with BLOCK alone: its history
    Edit {
        /// The .sclb
        project: PathBuf,
        /// The block (FB10, DB5)
        block: Option<String>,
        /// Keep this file as the block's source
        #[arg(long, value_name = "FILE", requires = "block", group = "action")]
        from: Option<PathBuf>,
        /// Take the block back to the generated source (the edits stay in its history)
        #[arg(long, requires = "block", group = "action")]
        revert: bool,
        /// Print the source a build writes for the block now (the edit in force, else the generated one)
        #[arg(long, requires = "block", group = "action")]
        show: bool,
        /// Print the generated source the edit in force was made over
        #[arg(long, requires = "block", group = "action")]
        show_base: bool,
        /// Print the source the build generates for the block, without its own edit (the other blocks' edits in force)
        #[arg(long, requires = "block", group = "action")]
        show_generated: bool,
        /// Block folder id; needed when the project has several
        #[arg(long)]
        folder: Option<String>,
        /// The generated source is the one `build --proposed` writes
        #[arg(long)]
        proposed: bool,
        /// Take the generated source from this build of the .sclb (no lift) instead of building the program again
        #[arg(long, value_name = "DIR")]
        build: Option<PathBuf>,
        /// A line kept with the edit (why it was made)
        #[arg(long, default_value = "")]
        note: String,
    },
    /// Draw the project as a read-only folder of texts for an agent that names it
    ///
    /// Draw the project as a read-only folder of text files for an agent that names the variables: blocks/ (the lifted SCL of an FC or FB, else its STL; the names accepted and the proposals waiting, each proposal marked `// proposed #ID: comment` at its declaration; a first line with the block's symbol, callers and instance DBs), db/ (a DB's members with values and comments, then who writes and reads each), udt/, symbols.csv, io.csv (the IO list, when imported), calls.md (who calls each block with the actuals), INDEX.md (what lies where; the STRUCTs laid out alike, those the code passes into each other (calls, block moves, whole assignments; the evidence per pair) apart from those alike only; the unnamed, proposed and accepted counts per block, the order of work from the bottom of the call graph up, how a name is given). Edits in the folder mean nothing: it is drawn again, writing only the files that changed, after propose, rename, accept, reject, withdraw, recheck --withdraw and view --apply, as the store remembers its export folders. `--refresh` draws again by hand (DIR, or every remembered folder without it)
    Export {
        /// The .sclb
        project: PathBuf,
        /// The export folder (default: export/ beside the .sclb); empty, absent or an earlier export of this project
        dir: Option<PathBuf>,
        /// Draw an export again instead of making one
        #[arg(long)]
        refresh: bool,
    },
    /// Render the project as a folder of text for git, editors and agents
    ///
    /// Every block's STL in <plc>/Blocks, the FCs and FBs lifted to SCL in <plc>/Source, under the names of the project and its name layer. A view whose files were edited since it was rendered is not rendered over
    View {
        /// The .sclb or the project folder
        project: PathBuf,
        /// The view folder (default: view/ beside the .sclb)
        dir: Option<PathBuf>,
        /// Render over the files changed since, dropping the changes
        #[arg(long)]
        restore: bool,
        /// Write nothing: show the changed files against the project as it renders now
        #[arg(long, conflicts_with = "restore")]
        diff: bool,
        /// Propose the names changed in the view's Symbols.sdf (each checked as rename checks it)
        #[arg(long, conflicts_with_all = ["restore", "diff"])]
        apply: bool,
        /// With --apply: give the names at once instead of proposing them
        #[arg(long, requires = "apply")]
        accept: bool,
    },
    /// List the program's symbols: addresses, timers, counters and blocks
    ///
    /// List the program's symbols: the I/Q/M/PI/PQ addresses, timers, counters its code uses or its symbol table names and every FC, FB and DB of the program (`unused` when no code calls or opens it), with the name shown and the blocks using each. A symbol is renamed as a variable of the block SYMBOLS: `sclbench rename plant.sclb SYMBOLS M10.3 pump_on`
    Symbols {
        /// The .sclb or the project folder
        project: PathBuf,
        /// Block folder id; needed when the project has several
        #[arg(long)]
        folder: Option<String>,
        /// Only the symbols still shown under their address
        #[arg(long)]
        unnamed: bool,
        /// Only the symbols shown under a name
        #[arg(long, conflicts_with = "unnamed")]
        named: bool,
        /// Only the symbols these blocks use, and the blocks themselves (repeatable or a comma list: FB10,FC7)
        #[arg(long, value_name = "BLOCK", value_delimiter = ',')]
        block: Vec<String>,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// The user's IO list as evidence for the names of the I/Q/PI/PQ symbols
    ///
    /// The user's IO list (addresses, tags, descriptions) as evidence for the names of the I/Q/PI/PQ symbols: `import` keeps a list and proposes its rows, `check` compares it with the IO the code uses, `template` writes the table to fill
    Io {
        #[command(subcommand)]
        action: IoCommand,
    },
    /// The plant's texts: manuals and descriptions kept in the project
    ///
    /// The plant's texts: `add` keeps manuals and descriptions in the project as originals (UTF-8, UTF-16 or cp1251/cp1252, read like an IO list; a PDF or a Word/Excel/ODF file is refused with the way to get text), and the command without `add` lists them
    Docs {
        /// The .sclb
        project: PathBuf,
        /// Print JSON instead of text
        #[arg(long, global = true)]
        json: bool,
        #[command(subcommand)]
        action: Option<DocsAction>,
    },
    /// Propose the names of the plant's own offline project for the blocks whose interface matches
    ///
    /// Every block of the .sclb whose interface still matches the offline block of the same kind and number (the rule `--names-from` reads), give each variable the offline declaration's name and comment as a proposal, source `offline`. Proposed, not accepted: the offline declaration is evidence of the authors' intent, and the reviewer decides whether the variable it declares is the one the upload's code handles (a block whose code differs gets its names too, the why saying `interface equal, code differs`). A variable with a proposal waiting is left as it is, so a second run stores nothing; a name the checks refuse is reported. Prints one line per block and the counts
    NamesFrom {
        /// The .sclb whose name layer takes the names
        project: PathBuf,
        /// The offline project: a block folder id of this project, or a project folder or .sclb (PROJECT, PROJECT:FOLDER)
        #[arg(value_name = "OFFLINE")]
        offline: String,
        /// Block folder id of the .sclb; needed when the project has several
        #[arg(long)]
        folder: Option<String>,
        /// Report what would be proposed and change nothing
        #[arg(long)]
        dry_run: bool,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// List the names of a .sclb by status
    ///
    /// List the names of a .sclb: proposed, accepted, rejected, replaced (accepted until another name was), withdrawn (taken back undecided, `superseded by #id` when a newer proposal took its place)
    Names {
        /// The .sclb
        project: PathBuf,
        /// Only names with this status
        #[arg(long, value_enum)]
        status: Option<Status>,
        /// Only names of this source: `user` (given by you), `agent` (an agent's script or a person's file through `propose`), `llm` (`sclbench name`), `io-truth` (the IO list), `offline` (`names-from`, the plant's offline project); repeatable or a comma list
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
    },
    /// Accept proposed names by id (the name a variable had is replaced)
    Accept {
        /// The .sclb
        project: PathBuf,
        #[arg(required = true)]
        ids: Vec<i64>,
    },
    /// Reject proposed names by id
    Reject {
        /// The .sclb
        project: PathBuf,
        #[arg(required = true)]
        ids: Vec<i64>,
    },
    /// Take proposals back by id before they are decided
    ///
    /// Status withdrawn; a name accepted or rejected stays. All or none: one id that is no proposal waiting withdraws nothing. To correct a proposal, `propose --file F --replace` puts the new one in its place
    Withdraw {
        /// The .sclb
        project: PathBuf,
        #[arg(required = true)]
        ids: Vec<i64>,
    },
    /// List the proposals waiting that today's name checks refuse, and take them back
    ///
    /// List the proposals waiting that today's name checks refuse (made before a rule existed, or against a block that changed), with the reason; they are not applied by `build --proposed` or the preview. With --withdraw they are taken back (status withdrawn, in the history)
    Recheck {
        /// The .sclb
        project: PathBuf,
        /// Withdraw the refused proposals
        #[arg(long)]
        withdraw: bool,
    },
    /// Commands on a STEP 7 project: its folder or a .sclb keeping it
    ///
    /// Commands on a STEP 7 project: its directory (the one holding the .s7p file) or a .sclb keeping it
    Project {
        #[command(subcommand)]
        action: ProjectCommand,
    },
    /// Inspect AWL/SCL blocks or an SDF symbol table
    Inspect {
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
    },
    /// Compare declaration layouts between upload and offline exports
    Compare {
        /// Source export of the uploaded blocks
        upload: PathBuf,
        /// Source export of the offline program
        offline: PathBuf,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// Reconcile the stored offline and upload STEP 7 projects and record per-block merge decisions
    Merge {
        #[command(subcommand)]
        action: MergeAction,
    },
    /// Compare a rebuilt project with the one it was built from
    ///
    /// The code of every block, the layout and values of every DB (exit 1 on any difference or missing block). With --reconcile: an offline project against an upload from the PLC
    Verify {
        /// The original project: STEP 7 folder or .sclb
        orig: PathBuf,
        /// The rebuilt project
        new: PathBuf,
        /// Block folder id of the original, as listed by `project folders` (the only live one by default)
        #[arg(long)]
        folder: Option<String>,
        /// Block folder id of the rebuilt project (the only live one, or the one named like the original's, by default)
        #[arg(long)]
        new_folder: Option<String>,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
        /// Also record the run (a verdict and one item per block) in this .sclb; the output is the same
        #[arg(long, value_name = "STORE.sclb")]
        record: Option<PathBuf>,
        /// After maintenance (`sclbench edit`, `build --patch`, the patch imported): the blocks changed on purpose, such as FB5,DB3. Exit 0 when exactly these differ (or are missing or extra) and everything else is equal; 1 on any other difference, an expected block equal on both sides or in neither project. Compare against the project the previous import made, which holds what the edits did not touch as this one does
        #[arg(
            long,
            value_name = "BLOCKS",
            value_delimiter = ',',
            conflicts_with = "reconcile"
        )]
        expect_changed: Vec<String>,
        /// Read the pair as OFFLINE (the first) against UPLOAD (the second) instead of original against rebuild: the comparison is the same, the classes are not. Per block: code equal, code differs, DB equal, DB actual values (structure equal, live values differ: not a failure), DB layout differs, only offline (not loaded; a hint when it may be an upload block under another number), UDT only offline (a PLC holds none: counted, not a difference), only upload (to recover). Shows code dates ("newer by date": evidence, not proof). Exit 1 only for code differs, DB layout differs and only upload; --json carries the classes; --html writes a self-contained HTML report
        #[arg(long, conflicts_with = "record")]
        reconcile: bool,
        /// Write a self-contained HTML reconcile report to this file (requires --reconcile)
        #[arg(long, value_name = "FILE", requires = "reconcile")]
        html: Option<PathBuf>,
    },
    /// The whole way back to a PLC program that runs as the original, step by step
    ///
    /// Build, import, verify, two smoke tests and their buffers compared; each step a run in the ledger.
    Chain {
        #[command(subcommand)]
        action: ChainAction,
    },
    /// The run ledger of a .sclb: the runs recorded in it, newest first
    ///
    /// The run ledger of a .sclb: the builds, imports, verifications and smoke tests recorded in it, newest first; with --items ID one run's items
    Runs {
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
    },
    /// The STEP 7 steps: import a build, a PLCSIM smoke test, the guest's state
    #[command(after_help = sclbench_cli::project::vm::config::FORMAT)]
    Vm {
        /// The settings file instead of ~/.config/sclbench/vm.toml (Windows %APPDATA%\sclbench\vm.toml)
        #[arg(long, global = true, value_name = "FILE")]
        config: Option<PathBuf>,
        /// Grant Users modify on STEP 7's folder when they lack it (guest mode only; otherwise, and always in local mode, the command refuses and prints the icacls line for an administrator)
        #[arg(long, global = true)]
        fix_acl: bool,
        /// On this PC (mode local), stop the STEP 7 helpers (s7sclapx, s7kafapx, s7wsvapx, s7tgtopx) and PLCSIM that are running; without it a job refuses while they do, as they may be your own editors with unsaved work. The guest mode always stops them. A window left open by STEP 7, PLCSIM or SCSDialogX (communication settings) blocks a job the same way: `status` exits 1 on it, the guest mode closes its process by PID before a job and refuses if it stays, local mode refuses without this option
        #[arg(long, global = true)]
        kill_step7: bool,
        #[command(subcommand)]
        action: VmAction,
    },
}

#[derive(Subcommand)]
enum VmAction {
    /// Import a build (host folder with the block folder inside) into a copy of an original project in the guest (import_build.ps1); prints compiled, failed and kept counts
    Import {
        /// Guest path of the original project folder
        #[arg(long, value_name = "GUEST_DIR")]
        original: String,
        /// Host folder of the build, holding the block folder, e.g. OUT/00000001 (the OUT of `sclbench build` itself, as `chain run` passes it). Under the shared folder it is used where it is, else copied there
        #[arg(long, value_name = "DIR")]
        build: PathBuf,
        /// The block folder inside the build
        #[arg(long, default_value = "00000001")]
        folder: String,
        /// Guest path of the upload project of a merged build (`merge build`; --original is then the offline project): its copy-other and generate-other blocks are copied from it, which is only read. Required by a build whose order.txt has copy-other, generate-other or drop lines, refused by any other (checked here before the VM is touched)
        #[arg(long, value_name = "GUEST_DIR")]
        other: Option<String>,
        /// The S7 program's name in --other (import_build.ps1 -OtherProgram)
        #[arg(long, requires = "other")]
        other_program: Option<String>,
        /// Maintenance: guest path of the project a previous import made (`imported_guest` of chain.json, `imported:` of vm import). The build's patch.txt (`build --patch BASE`, BASE the build that import took) is compiled into a copy of it instead of order.txt into a copy of --original, which stays the project a failed block is put back from; the previous import is only read. Refused without patch.txt, with --other, or when the copy would go where it is (give another --name)
        #[arg(long, value_name = "GUEST_DIR", conflicts_with = "other")]
        onto: Option<String>,
        /// Name of the copies in the guest (letters and digits); default from the build folder's name
        #[arg(long)]
        name: Option<String>,
        /// Where the summary and the transcript are fetched to
        #[arg(long, default_value = "vm-out", value_name = "DIR")]
        out: PathBuf,
        /// Copy the imported project back into this new or empty host folder (through the shared folder), for `sclbench verify` here
        #[arg(long, value_name = "DIR")]
        fetch: Option<PathBuf>,
        /// Leave the copies this run staged in the shared folder (vm-in/, vm-out/) in place
        #[arg(long)]
        keep_share: bool,
        /// Record the run in this .sclb
        #[arg(long, value_name = "STORE.sclb")]
        record: Option<PathBuf>,
        /// A line for the ledger
        #[arg(long, default_value = "")]
        note: String,
    },
    /// PLCSIM smoke test of a project in the guest (plcsim_smoke.ps1)
    ///
    /// Memory reset, download, RUN, mode and diagnostic buffer; prints download ok/failed, state end and the number of events.
    /// Exit 1 when the test failed (no block downloaded, a step failed), after it is recorded.
    Smoke {
        /// Guest path of the project folder, or its name under <work_guest>\sim
        #[arg(long, value_name = "GUEST_DIR")]
        project: String,
        /// plcsim_smoke.ps1 -Template: a project whose station reaches PLCSIM without a password
        #[arg(long)]
        template: Option<String>,
        /// plcsim_smoke.ps1 -Iface: the item of PLCSIM's interface combo (1 = PLCSIM(PROFIBUS))
        #[arg(long)]
        iface: Option<u32>,
        /// plcsim_smoke.ps1 -ProgramPath
        #[arg(long)]
        program_path: Option<String>,
        /// How long the CPU runs before its mode is read
        #[arg(long)]
        seconds: Option<u32>,
        /// Leave PLCSIM running (for an upload from it)
        #[arg(long)]
        keep: bool,
        /// plcsim_smoke.ps1 -TestAbort: a test of the download's retry
        #[arg(long, value_name = "BLOCK", hide = true)]
        test_abort: Option<String>,
        /// Leave the copies this run staged in the shared folder (vm-in/, vm-out/) in place
        #[arg(long)]
        keep_share: bool,
        /// Where the summary, the log and the diagnostic buffer are fetched to
        #[arg(long, default_value = "vm-out", value_name = "DIR")]
        out: PathBuf,
        /// Record the run in this .sclb
        #[arg(long, value_name = "STORE.sclb")]
        record: Option<PathBuf>,
        /// A line for the ledger
        #[arg(long, default_value = "")]
        note: String,
    },
    /// Does the guest answer, and is it fit for a job
    Status,
}

#[derive(Subcommand)]
enum ChainAction {
    /// Run the chain on a .sclb, step by step, each step a run in the ledger
    ///
    /// Build (into WORK/build) → import into a copy of the original in the STEP 7 VM, the imported project fetched back into WORK/import/project → verify (the original the store holds against the import) → PLCSIM smoke test of the original → of the rebuild → their diagnostic buffers compared without time stamps. The VM's steps are `sclbench vm import` and `vm smoke` with the local vm.toml (see `vm --help`). Each step is a run in the store's ledger, its `args` starting `chain=ID step=STEP`; a failed step stops the chain, a step that differs does not. What each step leaves is kept in WORK/chain.json, so --from resumes where the chain stopped; a step run again forgets what the steps depending on it left. Prints `STEP<TAB>VERDICT<TAB>run ID<TAB>N s<TAB>SUMMARY` per step and `chain<TAB>ID<TAB>VERDICT<TAB>WORK`; exit 1 unless every step is ok
    Run {
        /// The .sclb (it holds the original project)
        store: PathBuf,
        /// Start at this step, with what the steps before it left in WORK
        #[arg(long, value_enum, value_name = "STEP")]
        from: Option<project::chain::Step>,
        /// Run this step only
        #[arg(long, value_enum, value_name = "STEP", conflicts_with = "from")]
        only: Option<project::chain::Step>,
        /// The work folder (default: chain/ beside the .sclb); one chain of one store
        #[arg(long, value_name = "DIR")]
        work: Option<PathBuf>,
        /// Build with the proposals waiting as if accepted
        #[arg(long)]
        proposed: bool,
        /// Block folder id; needed when the project has several (kept for the next runs)
        #[arg(long)]
        folder: Option<String>,
        /// Guest path of the original project, which the import copies and the first smoke test runs (kept for the next runs)
        #[arg(long, value_name = "GUEST_DIR")]
        original_guest: Option<String>,
        /// An import made outside the chain: the host folder of the imported project, for verify (with --from verify or later)
        #[arg(long, value_name = "DIR")]
        imported: Option<PathBuf>,
        /// An import made outside the chain: its guest path, for the rebuild's smoke test (with --from verify or later)
        #[arg(long, value_name = "GUEST_DIR")]
        imported_guest: Option<String>,
        /// A smoke test of the original made outside the chain: its diagnostic buffer (LOG.diag.txt), for compare (with --from smoke-new or --only compare)
        #[arg(long, value_name = "FILE")]
        diag_orig: Option<PathBuf>,
        /// A smoke test of the rebuild made outside the chain: its diagnostic buffer, for compare (with --only compare)
        #[arg(long, value_name = "FILE")]
        diag_new: Option<PathBuf>,
        /// Both smoke tests: plcsim_smoke.ps1 -Template, a guest project whose station reaches PLCSIM without a password (kept for the next runs)
        #[arg(long, value_name = "GUEST_DIR")]
        template: Option<String>,
        /// Both smoke tests: plcsim_smoke.ps1 -Iface, the item of PLCSIM's interface combo, 1 = PLCSIM(PROFIBUS) (kept for the next runs)
        #[arg(long)]
        iface: Option<u32>,
        /// A line of the user's own on every run of the chain
        #[arg(long, default_value = "")]
        note: String,
        /// Its VM steps: stop the STEP 7 helpers, PLCSIM and the windows that block a job on this PC (mode local) instead of refusing; the guest mode always stops them. Checked before each VM step
        #[arg(long)]
        kill_step7: bool,
    },
}

#[derive(Subcommand)]
enum RunsAction {
    /// Record a run made outside sclbench from its script's JSON summary (import.json, OUT.json; kind read from the file) or text log (import_build.ps1 transcript or plcsim_smoke.ps1 log with LOG.diag.txt beside it)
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

#[derive(Clone, Copy, clap::ValueEnum)]
enum Source {
    User,
    Agent,
    Llm,
    #[value(name = "io-truth")]
    IoTruth,
    Offline,
}

impl From<Source> for sclbench_db::NameSource {
    fn from(source: Source) -> Self {
        match source {
            Source::User => Self::User,
            Source::Agent => Self::Agent,
            Source::Llm => Self::Llm,
            Source::IoTruth => Self::IoTruth,
            Source::Offline => Self::Offline,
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

#[derive(Subcommand)]
enum DocsAction {
    /// Keep text files of the plant (descriptions, manuals, function descriptions, alarm lists) in the project as originals of their own: each file whole, under its own name, in the encoding it came in. A file of a name kept already is refused unless --replace
    Add {
        /// The text files: .txt, .md, .csv, .sdf, ... (a PDF or a Word/Excel/ODF file is refused with the way to get text)
        #[arg(required = true)]
        file: Vec<PathBuf>,
        /// Keep a file in place of the document of the same name
        #[arg(long)]
        replace: bool,
    },
}

#[derive(Subcommand)]
enum IoCommand {
    /// Read an IO list (CSV, TSV or a STEP 7 symbol table export) and propose its rows for the symbols at their addresses
    ///
    /// Read an IO list (CSV or TSV with ; , or TAB, UTF-8, UTF-16 or cp1251/cp1252; or a STEP 7 symbol table export, .sdf) and propose its rows for the symbols at their addresses: the tag is the name (when it passes rename's checks), the description the comment (80 characters at most), the source `io-truth` and the why `IO list FILE:ROW: TAG | DESCRIPTION`. The addresses may be written `I 0.0`, `I0.0`, `E 0.0`, `%I0.0`, `IW 256`, `PEW256`, `A 4.1` ...; a row that reads as none is listed as skipped. A row whose address is named already (another name than the tag) is a conflict and not proposed; a tag that cannot be a name is listed as name-needed with the tag and description for an agent to name; a second row for an address is a duplicate and left out. The list is kept in the project as an original, for `io check` and `status`. An .xlsx is not read: convert it first (soffice --headless --convert-to csv FILE.xlsx). The columns are found by their header (address/Adresse/operand, name/tag/symbol, comment/Kommentar, and optionally type/Datentyp, each also by its Russian word), or given with --sheet-cols; without either (no header row, or one in another language) they are told from the cells: the column reading as addresses, one word a row for the name, several words for the description, data types for the type; the summary says so with the --sheet-cols line that reads the list the same way, and when the cells do not tell them apart the error gives the line to try. A type column gives the symbol its data type when it names an elementary type other than the address's width (INT on PQW 256); a type the width cannot hold is left out with a note
    Import {
        /// The .sclb
        project: PathBuf,
        /// The list: .csv, .tsv, .txt or .sdf
        file: PathBuf,
        /// Block folder id; needed when the project has several
        #[arg(long)]
        folder: Option<String>,
        /// Columns counted from 1 when the list has no header row: address=1,name=2,comment=3,type=4 (name or comment may be left out, type too)
        #[arg(long, value_name = "SPEC")]
        sheet_cols: Option<String>,
        /// Report what would be proposed and change nothing
        #[arg(long)]
        dry_run: bool,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// Compare the imported IO lists with the IO the code uses
    Check {
        /// The .sclb
        project: PathBuf,
        /// Block folder id; needed when the project has several
        #[arg(long)]
        folder: Option<String>,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// Write the IO table the user fills at intake
    Template {
        /// The .sclb
        project: PathBuf,
        /// The CSV to write
        out: PathBuf,
        /// Block folder id; needed when the project has several
        #[arg(long)]
        folder: Option<String>,
        /// Write over OUT when it exists
        #[arg(long)]
        force: bool,
    },
}

#[derive(Subcommand)]
enum ProjectCommand {
    /// List the block folders of the project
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
        /// Select a SUBBLKTYP code (defaults to the first subblock)
        #[arg(long)]
        subblock: Option<usize>,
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
        names_from: Option<String>,
        /// Write every block as DIR/FCn.awl, DIR/DBn.awl, ... and print one status line per block, decoding the
        /// project once (a block at a time reads the whole folder again each time). DIR must be empty or new
        #[arg(long, value_name = "DIR", conflicts_with_all = ["block", "raw"], required_unless_present = "block")]
        out: Option<PathBuf>,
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
    /// Lift an FC or FB compiled from S7-SCL back to SCL source, or every FC and FB into a directory
    Lift {
        /// Project directory (holding the .s7p file) or a .sclb
        project: PathBuf,
        /// Block name such as FC12 or FB3 (case-insensitive); omit it for every FC and FB with --out
        block: Option<String>,
        /// Block folder id as listed by `project folders`; needed when the project has several
        #[arg(long)]
        folder: Option<String>,
        #[arg(long, value_name = "FOLDER|PROJECT[:FOLDER]", help = NAMES_FROM_HELP)]
        names_from: Option<String>,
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
        names_from: Option<String>,
    },
}

/// What `--names-from` takes, for every command that has it.
const NAMES_FROM_HELP: &str = "Name blocks that keep no declaration text (an upload) from the offline block of the same kind and number whose interface matches \
(equal records, or equal decoded layout: the same pad and DB encoding rules as verify). FOLDER: a block folder id of this project; \
PROJECT: another project's folder or .sclb (its only block folder), PROJECT:FOLDER for one of several. A block whose code differs \
gets the names too, as the interface is what they refer to";

#[derive(Subcommand)]
enum MergeAction {
    /// Show the reconcile status and per-block merge decisions (exit 1 while any differing block is undecided or stale)
    Status {
        /// The .sclb
        project: PathBuf,
        /// Upload block folder id
        #[arg(long)]
        folder: Option<String>,
        /// Offline block folder id
        #[arg(long)]
        offline_folder: Option<String>,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// Set the merge decision for one or more blocks
    Set {
        /// The .sclb
        project: PathBuf,
        /// Which side to keep: offline, upload, merged-db, or drop
        #[arg(long, value_enum)]
        take: MergeTake,
        /// Block names (e.g. FB10 DB20 or FB10,DB20)
        #[arg(required = true)]
        blocks: Vec<String>,
        /// Optional reason for the decision
        #[arg(long, default_value = "")]
        reason: String,
        /// Upload block folder id
        #[arg(long)]
        folder: Option<String>,
        /// Offline block folder id
        #[arg(long)]
        offline_folder: Option<String>,
    },
    /// Remove stored merge decisions for one or more blocks (returning them to their class default or undecided)
    Unset {
        /// The .sclb
        project: PathBuf,
        /// Block names (e.g. FB10 DB20 or FB10,DB20)
        #[arg(required = true)]
        blocks: Vec<String>,
        /// Upload block folder id
        #[arg(long)]
        folder: Option<String>,
        /// Offline block folder id
        #[arg(long)]
        offline_folder: Option<String>,
    },
    /// Write a self-contained HTML reconcile report with the stored merge decisions
    Report {
        /// The .sclb
        project: PathBuf,
        /// Output HTML file
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        /// Upload block folder id
        #[arg(long)]
        folder: Option<String>,
        /// Offline block folder id
        #[arg(long)]
        offline_folder: Option<String>,
    },
    /// Write STEP 7 import sources (order.txt, .scl, .awl, Symbols.sdf) for the merged project relative to an offline copy
    ///
    /// Refused while the store has edits in force (`sclbench edit`): an edit is made over the text `build` writes under the layer's names, which a merge build does not write; take them back with `edit --revert` first.
    Build {
        /// The .sclb
        project: PathBuf,
        /// Output build folder (default: merge-build/ beside the .sclb)
        out: Option<PathBuf>,
        /// Upload block folder id
        #[arg(long)]
        folder: Option<String>,
        /// Offline block folder id
        #[arg(long)]
        offline_folder: Option<String>,
        /// Include waiting name proposals as if accepted
        #[arg(long)]
        proposed: bool,
    },
    /// Check the merged STEP 7 project (merge build imported with `vm import --other`, fetched back) against the decisions
    ///
    /// Every block compared, as `verify` compares, with the side it was taken from: offline and upload blocks with that side's block, a merged DB with the offline layout and the upload's values, a dropped block must be absent. One line per block: block, choice, equal | differs (what) | missing | unexpected; exit 1 on anything not equal.
    Verify {
        /// The .sclb
        project: PathBuf,
        /// The merged STEP 7 project folder (fetched back from the import)
        merged: PathBuf,
        /// Block folder id of the merged project (default: the only live one, or the one named like the offline one's)
        #[arg(long)]
        folder: Option<String>,
        /// Upload block folder id in the .sclb
        #[arg(long)]
        upload_folder: Option<String>,
        /// Offline block folder id in the .sclb
        #[arg(long)]
        offline_folder: Option<String>,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum MergeTake {
    Offline,
    Upload,
    MergedDb,
    Drop,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum ImportRole {
    Upload,
    Offline,
}

fn main() {
    exit::run_guarded(run);
}

fn run() -> Result<(), Failure> {
    match Args::parse().command {
        Command::Import {
            step7,
            project,
            role,
            replace,
        } => import::run(
            &step7,
            &project,
            match role {
                ImportRole::Upload => import::Role::Upload,
                ImportRole::Offline => import::Role::Offline,
            },
            replace,
        ),
        Command::Status {
            project,
            json,
            by_block,
            paths,
        } => status::run(
            &project,
            status::Options {
                json,
                by_block,
                paths,
            },
        ),
        Command::Report {
            project,
            out,
            proposed,
        } => report::run(&project, &out, proposed),
        Command::Vars {
            project,
            block,
            folder,
            json,
            proposed,
            unnamed,
            depth,
            var,
        } => naming::vars(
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
        ),
        Command::Rename {
            project,
            block,
            var,
            name,
            folder,
            why,
            comment,
            data_type,
            accept,
        } => project::export::follow(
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
        ),
        Command::Context {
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
        } => {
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
        Command::Addr {
            project,
            address,
            folder,
            json,
            proposed,
        } => project::addr::run(
            &project,
            &address,
            project::context::Ask {
                folder: folder.as_deref(),
                json,
                proposed,
            },
        ),
        Command::Grep {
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
        } => project::grep::run(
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
        ),
        Command::Build {
            project,
            out,
            folder,
            proposed,
            patch,
            allow_stale_callers,
        } => project::build::run(
            &project,
            &project::build::Ask {
                out: out.as_deref(),
                folder: folder.as_deref(),
                proposed,
                patch: patch.as_deref(),
                allow_stale_callers,
            },
        ),
        Command::Edit {
            project,
            block,
            from,
            revert,
            show,
            show_base,
            show_generated,
            folder,
            proposed,
            build,
            note,
        } => {
            use project::edit::Action;
            let action = match (from.as_deref(), revert, show, show_base, show_generated) {
                (Some(file), ..) => Action::From(file),
                (_, true, ..) => Action::Revert,
                (_, _, true, ..) => Action::Show,
                (_, _, _, true, _) => Action::ShowBase,
                (_, _, _, _, true) => Action::ShowGenerated,
                _ => Action::History,
            };
            project::edit::run(
                &project,
                &project::edit::Ask {
                    block: block.as_deref(),
                    folder: folder.as_deref(),
                    action,
                    proposed,
                    build: build.as_deref(),
                    note: &note,
                },
            )
        }
        Command::View {
            project,
            dir,
            restore,
            diff,
            apply,
            accept,
        } => match (diff, apply) {
            (true, _) => project::folder_view::diff(&project, dir.as_deref()),
            (_, true) => project::export::follow(
                &project,
                view_apply::apply(&project, dir.as_deref(), accept),
            ),
            _ => project::folder_view::run(&project, dir.as_deref(), restore),
        },
        Command::Export {
            project,
            dir,
            refresh,
        } => project::export::run(&project, dir.as_deref(), refresh),
        Command::Symbols {
            project,
            folder,
            unnamed,
            named,
            block,
            json,
        } => naming::symbols::run(
            &project,
            &naming::symbols::Request {
                folder: folder.as_deref(),
                unnamed,
                named,
                blocks: &block,
                json,
            },
        ),
        Command::Name {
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
        } => naming::llm::run(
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
        ),
        Command::Propose {
            project,
            file,
            like,
            sub,
            folder,
            quiet,
            refused,
            replace,
            dry_run,
        } => match (file, like.as_deref()) {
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
        },
        Command::Names {
            project,
            status,
            source,
            block,
            var,
            folder,
            json,
        } => naming::names(
            &project,
            &naming::NamesAsk {
                status: status.map(Into::into),
                sources: &source.iter().map(|s| (*s).into()).collect::<Vec<_>>(),
                blocks: &block,
                vars: &var,
                folder: folder.as_deref(),
                json,
            },
        ),
        Command::NamesFrom {
            project,
            offline,
            folder,
            dry_run,
            json,
        } => {
            let done = naming::offline::run(&naming::offline::Request {
                project: &project,
                offline: &offline,
                folder: folder.as_deref(),
                dry_run,
                json,
            });
            match dry_run {
                true => done,
                false => project::export::follow(&project, done),
            }
        }
        Command::Docs {
            project,
            json,
            action,
        } => match action {
            None => docs::list(&project, json),
            // the documents go into the export folder an agent greps
            Some(DocsAction::Add { file, replace }) => project::export::follow(
                &project,
                docs::add(&docs::Add {
                    project: &project,
                    files: &file,
                    replace,
                    json,
                }),
            ),
        },
        Command::Io { action } => match action {
            IoCommand::Import {
                project,
                file,
                folder,
                sheet_cols,
                dry_run,
                json,
            } => {
                let done = io::import(
                    &project,
                    &io::Request {
                        file: &file,
                        folder: folder.as_deref(),
                        columns: sheet_cols.as_deref(),
                        dry_run,
                        json,
                    },
                );
                match dry_run {
                    true => done,
                    false => project::export::follow(&project, done),
                }
            }
            IoCommand::Check {
                project,
                folder,
                json,
            } => io::check(&project, folder.as_deref(), json),
            IoCommand::Template {
                project,
                out,
                folder,
                force,
            } => io::write(
                &project,
                &out,
                &io::Ask {
                    folder: folder.as_deref(),
                    force,
                },
            ),
        },
        Command::Accept { project, ids } => {
            project::export::follow(&project, naming::decide(&project, &ids, true))
        }
        Command::Reject { project, ids } => {
            project::export::follow(&project, naming::decide(&project, &ids, false))
        }
        Command::Withdraw { project, ids } => {
            project::export::follow(&project, naming::withdraw(&project, &ids))
        }
        Command::Recheck { project, withdraw } => {
            let done = naming::recheck(&project, withdraw);
            match withdraw {
                true => project::export::follow(&project, done),
                false => done,
            }
        }
        Command::Project { action } => run_project(action),
        Command::Inspect {
            files,
            json,
            decl,
            encoding,
        } => inspect::run(&files, json, decl, &encoding),
        Command::Compare {
            upload,
            offline,
            json,
        } => compare::run(&upload, &offline, json),
        Command::Merge { action } => match action {
            MergeAction::Status {
                project,
                folder,
                offline_folder,
                json,
            } => {
                project::merge::status(&project, folder.as_deref(), offline_folder.as_deref(), json)
            }
            MergeAction::Set {
                project,
                take,
                blocks,
                reason,
                folder,
                offline_folder,
            } => project::merge::set(
                &project,
                match take {
                    MergeTake::Offline => sclbench_db::MergeChoice::Offline,
                    MergeTake::Upload => sclbench_db::MergeChoice::Upload,
                    MergeTake::MergedDb => sclbench_db::MergeChoice::MergedDb,
                    MergeTake::Drop => sclbench_db::MergeChoice::Drop,
                },
                &blocks,
                &reason,
                folder.as_deref(),
                offline_folder.as_deref(),
            ),
            MergeAction::Unset {
                project,
                blocks,
                folder,
                offline_folder,
            } => project::merge::unset(
                &project,
                &blocks,
                folder.as_deref(),
                offline_folder.as_deref(),
            ),
            MergeAction::Report {
                project,
                out,
                folder,
                offline_folder,
            } => report::reconcile::run_store(
                &project,
                &out,
                folder.as_deref(),
                offline_folder.as_deref(),
            ),
            MergeAction::Build {
                project,
                out,
                folder,
                offline_folder,
                proposed,
            } => project::build::merge::run(
                &project,
                &project::build::merge::Ask {
                    out: out.as_deref(),
                    folder: folder.as_deref(),
                    offline_folder: offline_folder.as_deref(),
                    proposed,
                },
            ),
            MergeAction::Verify {
                project,
                merged,
                folder,
                upload_folder,
                offline_folder,
                json,
            } => project::merge::verify::run(
                &project,
                &project::merge::verify::Ask {
                    merged: &merged,
                    folder: folder.as_deref(),
                    upload_folder: upload_folder.as_deref(),
                    offline_folder: offline_folder.as_deref(),
                    json,
                },
            ),
        },
        Command::Verify {
            orig,
            new,
            folder,
            new_folder,
            json,
            record: _,
            expect_changed: _,
            reconcile: true,
            html,
        } => {
            let opts = project::reconcile::Options {
                folder,
                new_folder,
                json,
            };
            let result = project::reconcile::compute(&orig, &new, &opts, html.is_some())?;
            project::reconcile::print_output(&result, opts.json)?;
            if let Some(html_path) = &html {
                report::reconcile::write(html_path, &result, &orig, &new)?;
            }
            match result.failed() {
                false => Ok(()),
                true => Err(exit::Failure::input_reported()),
            }
        }
        Command::Verify {
            orig,
            new,
            folder,
            new_folder,
            json,
            record,
            expect_changed,
            reconcile: false,
            html: _,
        } => project::equivalence::run(
            &orig,
            &new,
            &project::equivalence::Options {
                folder,
                new_folder,
                json,
                record,
                expect_changed,
            },
        ),
        Command::Vm {
            config,
            fix_acl,
            kill_step7,
            action,
        } => {
            let common = project::vm::Common {
                config,
                fix_acl,
                kill_step7,
            };
            match action {
                VmAction::Import {
                    original,
                    build,
                    other,
                    other_program,
                    onto,
                    folder,
                    name,
                    out,
                    fetch,
                    keep_share,
                    record,
                    note,
                } => project::vm::import(
                    &common,
                    &project::vm::import::Options {
                        original,
                        build,
                        other,
                        other_program,
                        onto,
                        folder,
                        name,
                        out,
                        fetch,
                        keep_share,
                        record,
                        note,
                    },
                ),
                VmAction::Smoke {
                    project,
                    template,
                    iface,
                    program_path,
                    seconds,
                    keep,
                    test_abort,
                    keep_share,
                    out,
                    record,
                    note,
                } => project::vm::smoke(
                    &common,
                    &project::vm::smoke::Options {
                        project,
                        template,
                        iface,
                        program_path,
                        seconds,
                        keep,
                        test_abort,
                        keep_share,
                        out,
                        record,
                        note,
                    },
                ),
                VmAction::Status => project::vm::status(&common),
            }
        }
        Command::Chain {
            action:
                ChainAction::Run {
                    store,
                    from,
                    only,
                    work,
                    proposed,
                    folder,
                    original_guest,
                    imported,
                    imported_guest,
                    diag_orig,
                    diag_new,
                    template,
                    iface,
                    note,
                    kill_step7,
                },
        } => project::chain::run(
            &store,
            &project::chain::Options {
                work,
                from,
                only,
                proposed,
                folder,
                original_guest,
                imported,
                imported_guest,
                diag_orig,
                diag_new,
                template,
                iface,
                note,
                kill_step7,
            },
        ),
        Command::Runs {
            store,
            json,
            items,
            action,
        } => match action {
            None => project::runs::list(&store, json, items),
            Some(RunsAction::Add { kind, from, note }) => {
                let kind = kind.and_then(|k| sclbench_db::RunKind::from_code(&k));
                project::runs::add(&store, kind, &from, &note)
            }
        },
    }
}

fn run_project(action: ProjectCommand) -> Result<(), Failure> {
    match action {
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
        ProjectCommand::Stl {
            project,
            block,
            folder,
            names_from,
            out,
            raw,
            offsets,
            registers,
        } => project::stl::run(
            &project,
            folder.as_deref(),
            match (&block, &out) {
                (Some(block), _) => project::stl::Target::Block(block),
                (None, Some(dir)) => project::stl::Target::Out(dir),
                (None, None) => unreachable!("clap requires a block or --out"),
            },
            names_from.as_deref(),
            raw,
            &project::stl::Annotations {
                offsets,
                registers,
                exact_reals: false,
            },
        ),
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
            names_from.as_deref(),
            block.as_deref(),
            out.as_deref(),
            report.as_deref(),
            model_report.as_deref(),
        ),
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
    }
}
