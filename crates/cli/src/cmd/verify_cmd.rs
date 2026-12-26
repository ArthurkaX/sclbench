use sclbench_cli::{exit::Failure, project, report};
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
