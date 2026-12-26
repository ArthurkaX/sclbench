use clap::Subcommand;
use sclbench_cli::{exit::Failure, project};
use std::path::PathBuf;

#[derive(clap::Args)]
/// The STEP 7 steps: import a build, a PLCSIM smoke test, the guest's state
#[command(after_help = sclbench_cli::project::vm::config::FORMAT)]
pub struct Vm {
    /// The settings file instead of ~/.config/sclbench/vm.toml (Windows %APPDATA%\sclbench\vm.toml)
    #[arg(long, global = true, value_name = "FILE")]
    config: Option<PathBuf>,
    /// Grant Users modify on STEP 7's folder when they lack it (guest mode only; otherwise, and always in local mode, the command refuses and prints the icacls line for an administrator)
    #[arg(long, global = true)]
    fix_acl: bool,
    /// On this PC (mode local), stop the STEP 7 helpers (s7sclapx, s7kafapx, s7wsvapx, s7tgtopx), the Rust import (s7daemon-cli, s7com32) and PLCSIM that are running; without it a job refuses while they do, as they may be your own editors with unsaved work. The guest mode always stops them. A window left open by STEP 7, PLCSIM or SCSDialogX (communication settings) blocks a job the same way: `status` exits 1 on it, the guest mode closes its process by PID before a job and refuses if it stays, local mode refuses without this option
    #[arg(long, global = true)]
    kill_step7: bool,
    #[command(subcommand)]
    action: VmAction,
}

impl Vm {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            config,
            fix_acl,
            kill_step7,
            action,
        } = self;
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
                other_folder,
                program_folder,
                onto,
                folder,
                name,
                out,
                fetch,
                keep_share,
                record,
                note,
                no_restamp,
            } => project::vm::import(
                &common,
                &project::vm::import::Options {
                    original,
                    build,
                    other,
                    other_program,
                    other_folder,
                    program_folder,
                    onto,
                    folder,
                    name,
                    out,
                    fetch,
                    keep_share,
                    record,
                    note,
                    no_restamp,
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
}

#[derive(Subcommand)]
enum VmAction {
    /// Import a build (host folder with the block folder inside) into a copy of an original project in the guest (s7daemon-cli import-build over s7com32.exe); prints compiled, failed and kept counts
    Import {
        /// Guest path of the original project folder
        #[arg(long, value_name = "GUEST_DIR")]
        original: String,
        /// Host folder of the build, holding the program folder named by --folder, e.g. OUT with Bausteine or Bausteine_00000012 inside (the OUT of `sclbench build` itself, as `chain run` passes it). Under the shared folder it is used where it is, else copied there
        #[arg(long, value_name = "DIR")]
        build: PathBuf,
        /// The program folder inside the build: the directory name `sclbench build` wrote (e.g. Bausteine or Bausteine_00000012), not the block folder id 00000012. Default 00000001 is for older builds; list OUT to see the directory
        #[arg(long, default_value = "00000001")]
        folder: String,
        /// Guest path of the upload project of a merged build (`merge build`; --original is then the offline project): its copy-other and generate-other blocks are copied from it, which is only read. A project on a mapped or network drive is copied locally in the guest for STEP 7. Required by a build whose order.txt has copy-other, generate-other or drop lines, refused by any other (checked here before the VM is touched)
        #[arg(long, value_name = "GUEST_DIR")]
        other: Option<String>,
        /// The S7 program's name in --other
        #[arg(long, requires = "other")]
        other_program: Option<String>,
        /// The S7 program's Blocks folder id in --other (for duplicate program names)
        #[arg(long, requires = "other")]
        other_folder: Option<String>,
        /// The S7 program's Blocks folder id in --original, as `project folders` lists it (for duplicate program names); without it, the id at the end of --folder's name (Bausteine_00000012), else the program holding the build's blocks
        #[arg(long, value_name = "ID")]
        program_folder: Option<String>,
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
        /// Pass --no-restamp to s7daemon-cli import-build (skip restamping conflicted kept blocks)
        #[arg(long)]
        no_restamp: bool,
    },
    /// PLCSIM smoke test of a project in the guest (s7daemon-cli plcsim-smoke over s7com32.exe)
    ///
    /// Memory reset, download, RUN, mode and diagnostic buffer; prints download ok/failed, state end and the number of events.
    /// Exit 1 when the test failed (no block downloaded, a step failed), after it is recorded.
    Smoke {
        /// Guest path of the project folder, or its name under <work_guest>\sim
        #[arg(long, value_name = "GUEST_DIR")]
        project: String,
        /// The template: a project whose station reaches PLCSIM without a password
        #[arg(long)]
        template: Option<String>,
        /// The item of PLCSIM's interface combo (1 = PLCSIM(PROFIBUS))
        #[arg(long)]
        iface: Option<u32>,
        /// The LogPath of an S7 program (default: the one with the most blocks)
        #[arg(long)]
        program_path: Option<String>,
        /// How long the CPU runs before its mode is read
        #[arg(long)]
        seconds: Option<u32>,
        /// Leave PLCSIM running (for an upload from it)
        #[arg(long)]
        keep: bool,
        /// A test of the download's retry: this block's first download fails as a lost connection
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
