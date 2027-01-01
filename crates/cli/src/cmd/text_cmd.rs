use sclbench_cli::{exit::Failure, project, view_apply};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
enum BuildTarget {
    #[value(name = "step7", alias = "step-7")]
    Step7,
    #[value(name = "tia")]
    Tia,
}

#[derive(clap::Args)]
/// Write import sources for STEP 7 or TIA Portal
///
/// For a stored S7-1500 card use build PLANT.sclb OUT --target tia [--dicts DIR].
///
/// One source per block into OUT/<plc>/ for each block folder: the lifted SCL of every FC and FB written in SCL that lifts (<type><number>_<symbol>.scl, under the accepted names, with their comments, an option line first), the sources of the DBs and UDTs with the layer's names (.awl, as the view shows them), the symbol table (Symbols.sdf) and order.txt, the order to compile them in (one BLOCK<TAB>FILE line per block: callee before caller, UDT before what uses it, FB before its instance DBs; BLOCK<TAB>copy for a block that does not lift, STL, LAD or an SCL block the lifter refuses, to be taken over as the project holds it; the layer's names of such a block are left out, as its copy keeps its own, and a `names` line says so). Every file is cp1252 with CRLF line ends. OUT is refused when it holds files but no record of a previous build
pub struct Build {
    /// The .sclb or the project folder
    project: PathBuf,
    /// The build folder (default: build/ beside the .sclb)
    out: Option<PathBuf>,
    /// What to write: step7 import sources (default; unchanged), or tia Portal external sources
    /// (one .scl/.awl/.db/.udt file per FC/FB/OB/DB/UDT, tia-order.txt, tia-notes.txt,
    /// tia-left-out.txt when blocks are left out and tia-tags.txt when there are tag symbols;
    /// not with --patch, and SFC/SFB are not written)
    #[arg(long, value_enum, default_value_t = BuildTarget::Step7, value_name = "TARGET")]
    target: BuildTarget,
    /// XML dictionary folder for an S7-1500 card project
    #[arg(long, value_name = "DIR")]
    dicts: Option<PathBuf>,
    /// Only this block folder, by id as `project folders` lists it (e.g. 00000012). OUT gets one directory per built program named after the S7 program (e.g. Bausteine or Bausteine_00000012), which is what `vm import --folder` expects
    #[arg(long)]
    folder: Option<String>,
    /// Build with the proposals waiting as if accepted
    #[arg(long)]
    proposed: bool,
    /// Write the plain FCs and FBs compiled from STL (which the build copies today) as AWL
    /// sources, under the name layer's names, into the program folder and order.txt as sources to
    /// compile; anything not plain (an OB, LAD/FBD, KNOW_HOW_PROTECT, STANDARD, an unknown
    /// instruction, missing or undecoded declarations) stays `copy` with the reason in the report
    #[arg(long)]
    stl_sources: bool,
    /// Ignore the ledger's results for the STL sources: write again a block the last import or
    /// verify sent back to copy (`--stl-sources`)
    #[arg(long)]
    retry_stl_sources: bool,
    /// The build imported before (OUT itself, say): <plc>/patch.txt is order.txt with every block that need not compile again as `copy`, for s7daemon-cli import-build --order-file patch.txt over the project that import made. A block compiles again when its source is not the base's, when it failed in the base's import (BASE/<plc>/import.json, which vm import and import-build leave), or it names one that compiles again (a caller, an instance DB, a user of a UDT)
    #[arg(long, value_name = "BASE")]
    patch: Option<PathBuf>,
    /// Write the build although an edit (`sclbench edit`) changes the interface copied blocks were compiled against: the parameters of an FB or FC a copied block calls (types and order of IN/OUT/IN_OUT, an FC's return type, a UDT of one), the members of a UDT a copied block names, the variables of a copied instance DB, the layout of an FB a copied FB holds as a multi-instance, the variables of a DB a copied block reads by address from where they move. Without it such a build is refused, nothing written; the import keeps those blocks as compiled, so change them in STEP 7 after it. A static added to an FB no copy holds, an initial value, a parameter renamed: no refusal
    #[arg(long)]
    allow_stale_callers: bool,
}

impl Build {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            out,
            target,
            dicts,
            folder,
            proposed,
            stl_sources,
            retry_stl_sources,
            patch,
            allow_stale_callers,
        } = self;
        if let Some(store) = sclbench_cli::io::card::project::open(&project)? {
            let usage =
                "S7-1500 card project: use build PLANT.sclb OUT --target tia [--dicts DIR] only";
            if target != BuildTarget::Tia
                || folder.is_some()
                || proposed
                || stl_sources
                || retry_stl_sources
                || patch.is_some()
                || allow_stale_callers
            {
                return Err(Failure::input(usage));
            }
            let out = out.as_deref().ok_or_else(|| Failure::input(usage))?;
            return sclbench_cli::io::card_build::build_project(store, out, dicts.as_deref());
        }
        if dicts.is_some() {
            return Err(Failure::input("--dicts requires an S7-1500 card project"));
        }
        if retry_stl_sources && !stl_sources {
            return Err(Failure::diagnostics(
                "--retry-stl-sources requires --stl-sources",
            ));
        }
        let target = match target {
            BuildTarget::Step7 => project::build::Target::Step7,
            BuildTarget::Tia => project::build::Target::Tia,
        };
        project::build::run(
            &project,
            &project::build::Ask {
                out: out.as_deref(),
                target,
                folder: folder.as_deref(),
                proposed,
                stl_sources,
                retry_stl_sources,
                patch: patch.as_deref(),
                allow_stale_callers,
            },
        )
    }
}

#[derive(clap::Args)]
/// Keep the user's source of one block in the .sclb: maintenance after the closure
///
/// The source a build writes for an FC or FB that lifts (its .scl) or for a DB or UDT built from source (its .awl), changed by the user (a comment, a constant, a line of code, an initial value) and kept as the block's new version: `build` writes it in place of the generated one, `build --patch BASE` compiles it and the blocks naming it. Each edit is a new row; the rows before it stay as the block's history, the originals as they are. Take the text from `--show` (or the build folder's file, cp1252 or UTF-8), change it, keep it with `--from`. The file must hold one block of the block's kind, named by number or as the generated source names it, ended, its declarations read, nothing outside it but blanks, `//` comments and an option line `{...}`; STEP 7 compiles it in the import, where a source that fails puts the original back. A block the build copies (not lifted, STL, an OB) has no source to edit and is refused. A build tells an edit made over another generated text than its own (a name accepted since, another lifter): the edit is built as stored, `--show-base` and `--show-generated` show the two. The generated text is what `build` writes, so by default the whole program is prepared and built as `build` does (every FC and FB lifted, a few seconds on a few hundred blocks); `--build DIR` reads it from a build of this .sclb already written instead (its order.txt and the block's file, unchanged since; no lift). `--from FILE --check` writes nothing: it says whether --from would keep the file and `build` take it (the build's refusal of an edit changing what copied blocks were compiled against included), exit 1 with the reason if not; a tool writing the source into STEP 7 asks it first, giving `--over CURRENT` the text STEP 7 holds now for a DB: a layout equal to CURRENT leaves the copies it would name already stale in STEP 7 (reported as `already_stale`, `ok: true`) instead of refusing. Without BLOCK: the edits in force; with BLOCK alone: its history
pub struct Edit {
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
    /// Block folder id; defaults to the only live folder with blocks, needed when several live folders have blocks
    #[arg(long)]
    folder: Option<String>,
    /// The generated source is the one `build --proposed` writes
    #[arg(long)]
    proposed: bool,
    /// Take the generated source from this build of the .sclb (no lift) instead of building the program again
    #[arg(long, value_name = "DIR")]
    build: Option<PathBuf>,
    /// With --from: say whether `edit --from` would keep the file and `build` take it, writing nothing.
    /// Refused (exit 1): no source of the block to edit (no such block, one the build copies), a file that is
    /// no source of the block (what --from refuses), an edit changing what copied blocks were compiled against
    /// (what `build` refuses without --allow-stale-callers; those of the other edits in force are not this
    /// edit's; the edit in force is checked as any text, as --from keeps one without this check). The generated
    /// source passes, the edit in force when nothing refuses it: --from keeps nothing then (a note says so). The program is built as `build` builds it, without the text and with it (--build gives only the generated source)
    #[arg(long, requires = "from")]
    check: bool,
    /// With --check on a DB: the text STEP 7 holds now. A layout equal to it changes no copied block against
    /// what STEP 7 has, so the copies are `already_stale` (ok, not refused); a differing layout is refused as
    /// without --over; so is one with an unreadable text or one of another block
    #[arg(long, value_name = "CURRENT", requires = "check")]
    over: Option<PathBuf>,
    /// With --check: one JSON object (block, folder, ok, refused: block|source|stale, reason, stale: [{block,
    /// copied, against}], already_stale: [{block, copied, against}], generate_first, with_them, lines_changed,
    /// keeps, note)
    #[arg(long, requires = "check")]
    json: bool,
    /// A line kept with the edit: why it was made, or where it came from (a tool writing STEP 7's text back
    /// gives its own, `changed in STEP 7`); shown in the history
    #[arg(long, default_value = "")]
    note: String,
}

impl Edit {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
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
            check,
            over,
            json,
            note,
        } = self;
        use project::edit::Action;
        let action = match (from.as_deref(), revert, show, show_base, show_generated) {
            (Some(file), ..) if check => Action::Check {
                file,
                over: over.as_deref(),
                json,
            },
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
}

#[derive(clap::Args)]
/// Render the project as a folder of text for git, editors and agents
///
/// Every block's STL in <plc>/Blocks, the FCs and FBs lifted to SCL in <plc>/Source, under the names of the project and its name layer. A view whose files were edited since it was rendered is not rendered over
pub struct View {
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
}

impl View {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            dir,
            restore,
            diff,
            apply,
            accept,
        } = self;
        match (diff, apply) {
            (true, _) => project::folder_view::diff(&project, dir.as_deref()),
            (_, true) => project::export::follow(
                &project,
                view_apply::apply(&project, dir.as_deref(), accept),
            ),
            _ => project::folder_view::run(&project, dir.as_deref(), restore),
        }
    }
}

#[derive(clap::Args)]
/// Draw the project as a read-only folder of texts for an agent that names it
///
/// Draw the project as a read-only folder of text files for an agent that names the variables. One live block folder holding blocks is exported at the root; with several nonempty live folders each program gets its own top-level folder (`Bausteine/`, `Bausteine_<id>/`, ...), and empty live folders are left out (a wholly empty project marks them empty). Inside: blocks/ (the lifted SCL of an FC or FB, else its STL; the names accepted and the proposals waiting, each proposal marked `// proposed #ID: comment` at its declaration; a first line with the block's symbol, callers and instance DBs), db/ (a DB's members with values and comments, then who writes and reads each), udt/, symbols.csv, io.csv (the IO list, when imported), calls.md (who calls each block with the actuals), INDEX.md (what lies where; the STRUCTs laid out alike, those the code passes into each other (calls, block moves, whole assignments; the evidence per pair) apart from those alike only; the unnamed, proposed and accepted counts per block, the order of work from the bottom of the call graph up, how a name is given). Edits in the folder mean nothing: it is drawn again, writing only the files that changed, after propose, rename, accept, reject, withdraw, recheck --withdraw and view --apply, as the store remembers its export folders. `--refresh` draws again by hand (DIR, or every remembered folder without it)
pub struct Export {
    /// XML dictionary folder for an S7-1500 card
    #[arg(long)]
    dicts: Option<PathBuf>,
    /// The .sclb
    project: PathBuf,
    /// The export folder (default: export/ beside the .sclb); empty, absent or an earlier export of this project
    dir: Option<PathBuf>,
    /// Draw an export again instead of making one
    #[arg(long)]
    refresh: bool,
}

impl Export {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            dir,
            refresh,
            dicts,
        } = self;
        use sclbench_cli::io::card;
        if let Some(store) = card::project::open(&project)? {
            if refresh {
                return Err(Failure::input(
                    "S7-1500 card: export to a new or empty folder without --refresh",
                ));
            }
            return sclbench_cli::io::card_text::export(store, &project, dir, dicts.as_deref());
        }
        if dicts.is_some() {
            return Err(Failure::input("--dicts requires an S7-1500 card project"));
        }
        project::export::run(&project, dir.as_deref(), refresh)
    }
}
