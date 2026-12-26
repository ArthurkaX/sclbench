use clap::Subcommand;
use sclbench_cli::{exit::Failure, project, report};
use std::path::PathBuf;

#[derive(clap::Args)]
/// Reconcile the stored offline and upload STEP 7 projects and record per-block merge decisions (there is no separate `merge plan`: `merge status` shows classes, conflicts and decisions, and `merge build` writes sources or lists what blocks the merge)
pub struct Merge {
    #[command(subcommand)]
    action: MergeAction,
}

impl Merge {
    pub fn run(self) -> Result<(), Failure> {
        let Self { action } = self;
        match action {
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
            } => {
                let choice = match take {
                    MergeTake::Offline => sclbench_db::MergeChoice::Offline,
                    MergeTake::Upload => sclbench_db::MergeChoice::Upload,
                    MergeTake::MergedDb => sclbench_db::MergeChoice::MergedDb,
                    MergeTake::Drop => sclbench_db::MergeChoice::Drop,
                };
                project::merge::set(
                    &project,
                    choice,
                    &blocks,
                    &reason,
                    folder.as_deref(),
                    offline_folder.as_deref(),
                )
            }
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
            other => run_build_or_verify(other),
        }
    }
}

fn run_build_or_verify(action: MergeAction) -> Result<(), Failure> {
    match action {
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
            import_result,
            json,
        } => project::merge::verify::run(
            &project,
            &project::merge::verify::Ask {
                merged: &merged,
                folder: folder.as_deref(),
                upload_folder: upload_folder.as_deref(),
                offline_folder: offline_folder.as_deref(),
                import_result: import_result.as_deref(),
                json,
            },
        ),
        _ => unreachable!(),
    }
}

#[derive(Subcommand)]
enum MergeAction {
    /// Show the reconcile status and per-block merge decisions (exit 1 while any differing block is undecided or stale)
    Status {
        /// The .sclb
        project: PathBuf,
        /// Upload block folder id (default: the only live folder with blocks)
        #[arg(long)]
        folder: Option<String>,
        /// Offline block folder id (default: the only live folder with blocks)
        #[arg(long)]
        offline_folder: Option<String>,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// Set the merge decision for one or more blocks (one block at a time, no automatic cascade; `merge status`/`merge build` list dependency conflicts and the blocks to change)
    Set {
        /// The .sclb
        project: PathBuf,
        /// Which side to keep: offline, upload, merged-db, or drop. merged-db is allowed only for a DB that differs in actual values (db_values_only), not for one whose layout differs (db_layout_differs)
        #[arg(long, value_enum)]
        take: MergeTake,
        /// Block names (e.g. FB10 DB20 or FB10,DB20)
        #[arg(required = true)]
        blocks: Vec<String>,
        /// Optional reason for the decision
        #[arg(long, default_value = "")]
        reason: String,
        /// Upload block folder id (default: the only live folder with blocks)
        #[arg(long)]
        folder: Option<String>,
        /// Offline block folder id (default: the only live folder with blocks)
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
        /// Upload block folder id (default: the only live folder with blocks)
        #[arg(long)]
        folder: Option<String>,
        /// Offline block folder id (default: the only live folder with blocks)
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
        /// Upload block folder id (default: the only live folder with blocks)
        #[arg(long)]
        folder: Option<String>,
        /// Offline block folder id (default: the only live folder with blocks)
        #[arg(long)]
        offline_folder: Option<String>,
    },
    /// Write STEP 7 import sources (order.txt, .scl, .awl, Symbols.sdf) for the merged project relative to an offline copy
    ///
    /// Refused while the store has edits in force (`sclbench edit`): an edit is made over the text `build` writes under the layer's names, which a merge build does not write; take them back with `edit --revert` first. Conflicts are listed and exit 1: a kept block using a dropped block or another side's block with a differing interface, a DB of one kind or origin replacing another under the same number (`DB kind differs: instance vs global`), and a DB coupled to a UDT of the other side with another layout. Decisions are not changed automatically, so set them with `merge set --take offline|upload|drop` and build again.
    Build {
        /// The .sclb
        project: PathBuf,
        /// Output build folder (default: merge-build/ beside the .sclb)
        out: Option<PathBuf>,
        /// Upload block folder id (default: the only live folder with blocks)
        #[arg(long)]
        folder: Option<String>,
        /// Offline block folder id (default: the only live folder with blocks)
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
        /// Block folder id of the merged project (default: the only live folder with blocks, or the one named like the offline one's)
        #[arg(long)]
        folder: Option<String>,
        /// Upload block folder id in the .sclb (default: the only live folder with blocks)
        #[arg(long)]
        upload_folder: Option<String>,
        /// Offline block folder id in the .sclb (default: the only live folder with blocks)
        #[arg(long)]
        offline_folder: Option<String>,
        /// The import's `import.json`: blocks whose source failed and were put back from the original are reported as `restored after a failed compile`, not equal. Without it the mark `vm import` leaves in the merged project is read (else `import.json` in it or beside it)
        #[arg(long, value_name = "FILE")]
        import_result: Option<PathBuf>,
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
