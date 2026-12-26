use clap::Subcommand;
use sclbench_cli::{exit::Failure, project};
use std::path::PathBuf;

#[derive(clap::Args)]
/// The whole way back to a PLC program that runs as the original, step by step
///
/// Build, import, verify, two smoke tests and their buffers compared; each step a run in the ledger.
pub struct Chain {
    #[command(subcommand)]
    action: ChainAction,
}

impl Chain {
    pub fn run(self) -> Result<(), Failure> {
        let ChainAction::Run {
            store,
            from,
            only,
            work,
            proposed,
            stl_sources,
            retry_stl_sources,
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
        } = self.action;
        project::chain::run(
            &store,
            &project::chain::Options {
                work,
                from,
                only,
                proposed,
                stl_sources,
                retry_stl_sources,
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
        )
    }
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
        /// Build plain STL FCs and FBs as AWL sources, as `sclbench build --stl-sources`
        #[arg(long)]
        stl_sources: bool,
        /// Ignore the ledger's results for the STL sources, as `sclbench build --retry-stl-sources` (`--stl-sources`)
        #[arg(long, requires = "stl_sources")]
        retry_stl_sources: bool,
        /// Block folder id; defaults to the only live folder with blocks, needed when several live folders have blocks (kept for the next runs)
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
        /// Both smoke tests: --template, a guest project whose station reaches PLCSIM without a password (kept for the next runs)
        #[arg(long, value_name = "GUEST_DIR")]
        template: Option<String>,
        /// Both smoke tests: --iface, the item of PLCSIM's interface combo, 1 = PLCSIM(PROFIBUS) (kept for the next runs)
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
