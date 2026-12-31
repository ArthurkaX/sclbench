use sclbench_cli::{exit::Failure, project, report, tia_verify};
use std::path::PathBuf;

#[derive(clap::Args)]
/// Compare a rebuilt project with the one it was built from
///
/// The code of every block, the layout and values of every DB (exit 1 on any difference or missing block). With --reconcile: an offline project against an upload from the PLC
pub struct Verify {
    /// The original project: STEP 7 folder or .sclb
    orig: PathBuf,
    /// The rebuilt project
    new: PathBuf,
    /// Block folder id of the original, as listed by `project folders` (the only live folder with blocks by default)
    #[arg(long)]
    folder: Option<String>,
    /// Block folder id of the rebuilt project (the only live folder with blocks, or the one named like the original's, by default)
    #[arg(long)]
    new_folder: Option<String>,
    /// Print JSON instead of text
    #[arg(long)]
    json: bool,
    /// Also record the run (a verdict and one item per block) in this .sclb; the output is the same
    #[arg(long, value_name = "STORE.sclb")]
    record: Option<PathBuf>,
    /// The import's `import.json`: blocks whose source failed in the import and were put back from the original are reported as `restored after a failed compile`, not equal. Without it the mark `vm import` leaves in the rebuilt project is read (else `import.json` in it or beside it)
    #[arg(long, value_name = "FILE", conflicts_with = "reconcile")]
    import_result: Option<PathBuf>,
    /// After maintenance (`sclbench edit`, `build --patch`, the patch imported): the blocks changed on purpose, such as FB5,DB3. Exit 0 when exactly these differ (or are missing or extra) and everything else is equal; 1 on any other difference, an expected block equal on both sides or in neither project. Compare against the project the previous import made, which holds what the edits did not touch as this one does
    #[arg(
        long,
        value_name = "BLOCKS",
        value_delimiter = ',',
        conflicts_with = "reconcile"
    )]
    expect_changed: Vec<String>,
    /// Treat the first project as a PLC upload. List UDTs found only in the rebuild without counting them as differences.
    #[arg(long, conflicts_with_all = ["reconcile", "expect_changed"])]
    original_upload: bool,
    /// Read the pair as OFFLINE (the first) against UPLOAD (the second) instead of original against rebuild: the comparison is the same, the classes are not. Per block: code equal, "interface equal, code differs" (one class: the interface matches, the code does not; JSON `interface_equal`), "code differs" (both do), DB equal, DB actual values (structure equal, live values differ: not a failure), DB layout differs, only offline (not loaded; a hint when it may be an upload block under another number), UDT only offline (a PLC holds none: counted, not a difference), only upload (to recover). Shows code dates ("newer by date": evidence, not proof). Exit 1 only for the two "code differs" classes, DB layout differs, only upload, or an upload folder with no blocks; --json carries the classes; --html writes a self-contained HTML report
    #[arg(long, conflicts_with = "record")]
    reconcile: bool,
    /// Write a self-contained HTML reconcile report to this file (requires --reconcile)
    #[arg(long, value_name = "FILE", requires = "reconcile")]
    html: Option<PathBuf>,
    /// With --reconcile: compare only these blocks, comma-separated (for a single-block recheck after a take)
    #[arg(
        long,
        value_name = "BLOCKS",
        value_delimiter = ',',
        requires = "reconcile"
    )]
    only: Vec<String>,
}

impl Verify {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            orig,
            new,
            folder,
            new_folder,
            json,
            record,
            import_result,
            expect_changed,
            original_upload,
            reconcile,
            html,
            only,
        } = self;
        if !reconcile {
            return project::equivalence::run(
                &orig,
                &new,
                &project::equivalence::Options {
                    folder,
                    new_folder,
                    json,
                    record,
                    expect_changed,
                    original_upload,
                    import_result,
                },
            );
        }
        let opts = project::reconcile::Options {
            folder,
            new_folder,
            json,
            only,
        };
        let result = project::reconcile::compute(&orig, &new, &opts, html.is_some())?;
        project::reconcile::print_output(&result, opts.json)?;
        if let Some(html_path) = &html {
            report::reconcile::write(html_path, &result, &orig, &new)?;
        }
        match result.failed() {
            false => Ok(()),
            true => Err(Failure::input_reported()),
        }
    }
}

/// `sclbench accept-diff`: list, accept and withdraw decisions about blocks that differ.
pub mod accept_diff {
    use clap::Subcommand;
    use sclbench_cli::exit::Failure;
    use sclbench_cli::project::verify::accept;
    use std::path::PathBuf;

    #[derive(clap::Args)]
    /// Look at the blocks that differ from the original after a write, compare
    /// their code and accept the difference (step 6)
    ///
    /// The rows and decisions live in the .sclb; the written copy is the one of
    /// the latest verify run of a copy this .sclb wrote unless --copy is given.
    pub struct AcceptDiff {
        #[command(subcommand)]
        action: Action,
    }

    #[derive(Subcommand)]
    enum Action {
        /// List the differing blocks, their code line counts, state and hash
        List {
            /// The .sclb
            project: PathBuf,
            /// The written copy folder (default: the latest verify of a copy this .sclb wrote)
            #[arg(long, value_name = "DIR")]
            copy: Option<PathBuf>,
            /// Original block folder id (default: as the verify run recorded)
            #[arg(long)]
            folder: Option<String>,
            /// Print JSON instead of text
            #[arg(long)]
            json: bool,
        },
        /// Accept one block's difference, with the hash seen in list or compare
        Accept {
            /// The .sclb
            project: PathBuf,
            /// The block, such as FC100
            block: String,
            /// Why the difference is acceptable (may be empty)
            #[arg(long, default_value = "")]
            reason: String,
            /// The current difference hash from list/compare
            #[arg(long, value_name = "HASH")]
            expect: String,
            /// The written copy folder (default: the latest verify of a copy this .sclb wrote)
            #[arg(long, value_name = "DIR")]
            copy: Option<PathBuf>,
            /// Original block folder id (default: as the verify run recorded)
            #[arg(long)]
            folder: Option<String>,
            /// Print JSON instead of text
            #[arg(long)]
            json: bool,
        },
        /// Take back an accepted decision
        Withdraw {
            /// The .sclb
            project: PathBuf,
            /// The block, such as FC100
            block: String,
            /// Original block folder id (default: the stored decision's folder)
            #[arg(long)]
            folder: Option<String>,
            /// Print JSON instead of text
            #[arg(long)]
            json: bool,
        },
    }

    impl AcceptDiff {
        pub fn run(self) -> Result<(), Failure> {
            match self.action {
                Action::List {
                    project,
                    copy,
                    folder,
                    json,
                } => accept::list(&project, copy.as_deref(), folder.as_deref(), json),
                Action::Accept {
                    project,
                    block,
                    reason,
                    expect,
                    copy,
                    folder,
                    json,
                } => accept::run_accept(
                    &project,
                    &block,
                    &reason,
                    &expect,
                    copy.as_deref(),
                    folder.as_deref(),
                    json,
                ),
                Action::Withdraw {
                    project,
                    block,
                    folder,
                    json,
                } => accept::run_withdraw(&project, &block, folder.as_deref(), json),
            }
        }
    }
}

/// `sclbench keep-original`: keep the original of a lifted FC or FB in every build.
pub mod keep_original {
    use clap::Args;
    use sclbench_cli::exit::Failure;
    use sclbench_cli::project::edit::keep_original;
    use std::path::PathBuf;

    #[derive(Args)]
    /// Keep the original of a lifted FC or FB in every later build and patch
    ///
    /// Forms: `keep-original PLANT.sclb BLOCK [--reason T] [--folder ID] [--dry-run]`,
    /// `keep-original PLANT.sclb BLOCK --withdraw`,
    /// `keep-original list PLANT.sclb [--json]`.
    pub struct KeepOriginal {
        /// The .sclb, or `list`
        #[arg(value_name = "PROJECT")]
        first: Option<String>,
        /// The block, or `list` after the .sclb
        #[arg(value_name = "BLOCK")]
        second: Option<String>,
        /// Why the original is kept (may be empty)
        #[arg(long, default_value = "")]
        reason: String,
        /// Original block folder id
        #[arg(long)]
        folder: Option<String>,
        /// Take the keep back
        #[arg(long)]
        withdraw: bool,
        /// Check the refusals and store nothing (prints what would be kept)
        #[arg(long)]
        dry_run: bool,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    }

    impl KeepOriginal {
        pub fn run(self) -> Result<(), Failure> {
            let first = self.first.ok_or_else(|| {
                Failure::input(
                    "usage: sclbench keep-original PLANT.sclb BLOCK [--reason T] [--folder ID] | \
                     keep-original PLANT.sclb BLOCK --withdraw | keep-original list PLANT.sclb",
                )
            })?;
            let list = |project: &str| {
                keep_original::list(
                    PathBuf::from(project).as_path(),
                    self.folder.as_deref(),
                    self.json,
                )
            };
            if first == "list" {
                let project = self
                    .second
                    .ok_or_else(|| Failure::input("keep-original list needs the .sclb"))?;
                return list(&project);
            }
            if self.second.as_deref() == Some("list") {
                return list(&first);
            }
            let block = self.second.ok_or_else(|| {
                Failure::input("keep-original needs BLOCK, or `list` to list the kept blocks")
            })?;
            if self.withdraw && self.dry_run {
                return Err(Failure::input(
                    "--withdraw and --dry-run do not go together",
                ));
            }
            let project = PathBuf::from(&first);
            match (self.withdraw, self.dry_run) {
                (true, _) => {
                    keep_original::withdraw(&project, &block, self.folder.as_deref(), self.json)
                }
                (false, true) => keep_original::dry_run(
                    &project,
                    &block,
                    &self.reason,
                    self.folder.as_deref(),
                    self.json,
                ),
                (false, false) => keep_original::keep(
                    &project,
                    &block,
                    &self.reason,
                    self.folder.as_deref(),
                    self.json,
                ),
            }
        }
    }
}

#[derive(clap::Args)]
/// Compare the texts exported from a TIA Portal project with the build they came from
///
/// Compares texts only, not behaviour and not compiled code. Every block in BUILD_DIR/tia-order.txt is equal, rounded (only REAL values differ and are equal in 7 significant digits), differs (with the first difference and both line numbers), or missing; exported blocks absent from the build are extra. Exits 0 only when every block is equal or rounded, else 1.
pub(crate) struct TiaVerify {
    /// The build folder, with tia-order.txt and its sources
    build_dir: PathBuf,
    /// The folder TIA Portal exported the block texts to
    export_dir: PathBuf,
    /// Print JSON instead of text
    #[arg(long)]
    json: bool,
}

impl TiaVerify {
    pub fn run(self) -> Result<(), Failure> {
        tia_verify::run(
            &self.build_dir,
            &self.export_dir,
            &tia_verify::Options { json: self.json },
        )
    }
}
