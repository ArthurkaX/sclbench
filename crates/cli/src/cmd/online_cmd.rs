use clap::Subcommand;
use sclbench_cli::{exit::Failure, project};
use std::path::PathBuf;

#[derive(clap::Args)]
/// The blocks of a CPU against the offline project
///
/// The blocks of a CPU against the offline project, from the TSV `s7daemon-cli online-list` writes (it runs beside STEP 7 through `s7com32.exe` in the interactive session and writes nothing to the CPU)
pub struct Online {
    #[command(subcommand)]
    action: OnlineAction,
}

#[derive(Subcommand)]
enum OnlineAction {
    /// Compare the CPU's blocks of a listing with the blocks of the offline project. Per block: equal (STEP 7's compare said so; "by time and size" when it did not run), values (a DB whose actual values differ at the same size; STEP 7's compare says so), same code with time stamps differing (compiled again from the same source), differs (code_time, size, step7: the fields that differ), only in CPU, only offline (not loaded). The offline side is read from the project's files: the code time and the MC7 length + 36, the work memory size STEP 7 shows. The size is the only layout evidence the listing carries, so a DB whose structure changed in place (the same size, a UDT-based DB against the CPU's flat upload) is a `values` too: exit 1 says a block is not equal, and only a read of the CPU block tells the two apart. With `--upload`, each `values` DB is checked against that upload by `verify --reconcile`'s rule: a differing layout is `differs` (field `layout`), and a DB the upload predates or lacks stays `values`, marked `unchecked`; the summary reports how many `values` were checked. SFCs and SFBs on one side only are left out (the CPU's own). Exit 1 on differs, values, only in CPU or only offline
    Compare {
        /// The offline project: STEP 7 folder or .sclb (the one the listing was made against)
        project: PathBuf,
        /// The TSV of `s7daemon-cli online-list`
        #[arg(long, value_name = "TSV")]
        from: PathBuf,
        /// Block folder id of the program, as listed by `project folders` (the only live folder with blocks by default)
        #[arg(long)]
        folder: Option<String>,
        /// An upload of the CPU the user has: a STEP 7 project folder, `PROJECT:FOLDER` or a `.sclb` (the one `verify --reconcile` reads). For every DB the listing called `values`, its layout is compared with the upload by the reconcile rule: a differing layout becomes `differs` (field `layout`), equal layout stays `values`. A DB the upload does not hold, or whose CPU time is newer than the upload's (its newest block time or its own copy), is left `values` and marked `unchecked`
        #[arg(long, value_name = "FOLDER|PROJECT[:FOLDER]|.sclb")]
        upload: Option<String>,
        /// Compare only these blocks, comma-separated (for a single-block recheck after a take)
        #[arg(long, value_name = "BLOCKS", value_delimiter = ',')]
        only: Vec<String>,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
}

impl Online {
    pub fn run(self) -> Result<(), Failure> {
        match self.action {
            OnlineAction::Compare {
                project,
                from,
                folder,
                upload,
                only,
                json,
            } => project::online::compare(
                &project,
                &from,
                &project::online::Options {
                    folder,
                    upload,
                    only,
                    json,
                },
            ),
        }
    }
}
