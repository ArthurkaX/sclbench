//! The `sclbench` binary: parses the command line and dispatches to one
//! module per subcommand.

mod chain_cmd;
mod docs_cmd;
mod hmi_cmd;
mod io_cmd;
mod merge_cmd;
mod misc_cmd;
mod names_cmd;
mod online_cmd;
mod project_cmd;
mod query_cmd;
mod sysif_cmd;
mod text_cmd;
mod verify_cmd;
mod vm_cmd;

use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use sclbench_cli::{exit, exit::Failure};

#[derive(Parser)]
/// Readable SCL back from S7-300/400 blocks: import a STEP 7 Classic project, lift its blocks, name the variables, build a project STEP 7 accepts, and verify it against the original.
#[command(
    name = "sclbench",
    version,
    after_help = "Typical order (`sclbench COMMAND --help` says more):\n  1. import   --step7 FOLDER PLANT.sclb   keep the STEP 7 project in a .sclb file\n  2. status   PLANT.sclb                  what is done and what is next\n     (optional plant evidence: `io`, `docs`, `hmi`, `evidence`)\n  3. export   PLANT.sclb DIR              texts for an agent to read; `name`, `propose` and `rename` give names\n  4. accept   PLANT.sclb ...              take proposed names (`reject`, `withdraw`, `recheck` undo or re-test)\n  5. build    PLANT.sclb OUT              write the project as SCL sources\n  6. report   PLANT.sclb --out FILE.html  one HTML file for colleagues\n  7. verify   ORIGINAL REBUILT            compare the project rebuilt from OUT (via STEP 7 or `vm import`) with its original\n\nExit codes:\n  0  the command completed without diagnostics\n  1  one or more files could not be read\n  2  invalid command or options, or parse diagnostics\n  3  `project lift`: the block cannot be lifted (the reason is on stderr)"
)]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Import(misc_cmd::Import),
    Status(misc_cmd::Status),
    Report(misc_cmd::Report),
    Vars(query_cmd::Vars),
    Rename(names_cmd::Rename),
    Propose(names_cmd::Propose),
    Name(names_cmd::Name),
    Context(query_cmd::Context),
    Grep(query_cmd::Grep),
    Addr(query_cmd::Addr),
    Build(text_cmd::Build),
    Edit(text_cmd::Edit),
    Export(text_cmd::Export),
    View(text_cmd::View),
    Symbols(query_cmd::Symbols),
    Io(io_cmd::Io),
    Docs(docs_cmd::Docs),
    Evidence(misc_cmd::Evidence),
    Hmi(hmi_cmd::Hmi),
    NamesFrom(names_cmd::NamesFrom),
    TakeNames(names_cmd::TakeNames),
    CodeNames(names_cmd::CodeNames),
    Names(names_cmd::Names),
    Accept(names_cmd::Accept),
    Reject(names_cmd::Reject),
    Withdraw(names_cmd::Withdraw),
    Recheck(names_cmd::Recheck),
    Project(project_cmd::Project),
    Inspect(misc_cmd::Inspect),
    Compare(misc_cmd::Compare),
    Merge(merge_cmd::Merge),
    Online(online_cmd::Online),
    Verify(verify_cmd::Verify),
    TiaVerify(verify_cmd::TiaVerify),
    AcceptDiff(verify_cmd::accept_diff::AcceptDiff),
    KeepOriginal(verify_cmd::keep_original::KeepOriginal),
    Chain(chain_cmd::Chain),
    Runs(misc_cmd::Runs),
    Vm(vm_cmd::Vm),
    Sysif(sysif_cmd::Sysif),
    Card(misc_cmd::Card),
}

fn main() {
    exit::run_guarded(run);
}

fn run() -> Result<(), Failure> {
    let matches = Args::command().get_matches();
    let is_card_diff = matches.subcommand_name() == Some("card")
        && matches
            .subcommand()
            .and_then(|(_, sub)| sub.subcommand_name())
            == Some("diff");
    if !is_card_diff
        && !matches!(
            matches.subcommand_name(),
            Some("status" | "export" | "build" | "docs")
        )
    {
        misc_cmd::refuse_card_projects(&matches)?;
    }
    let command = Args::from_arg_matches(&matches)
        .unwrap_or_else(|error| error.exit())
        .command;
    if !matches!(command, Command::Sysif(_)) {
        let prepared = sclbench_cli::sysif::prepare();
        if let Some(warning) = prepared.startup_warning() {
            eprintln!("{warning}");
        }
    }
    match command {
        Command::Import(cmd) => cmd.run(),
        Command::Status(cmd) => cmd.run(),
        Command::Report(cmd) => cmd.run(),
        Command::Vars(cmd) => cmd.run(),
        Command::Rename(cmd) => cmd.run(),
        Command::Propose(cmd) => cmd.run(),
        Command::Name(cmd) => cmd.run(),
        Command::Context(cmd) => cmd.run(),
        Command::Grep(cmd) => cmd.run(),
        Command::Addr(cmd) => cmd.run(),
        Command::Build(cmd) => cmd.run(),
        Command::Edit(cmd) => cmd.run(),
        Command::Export(cmd) => cmd.run(),
        Command::View(cmd) => cmd.run(),
        Command::Symbols(cmd) => cmd.run(),
        Command::Io(cmd) => cmd.run(),
        Command::Docs(cmd) => cmd.run(),
        Command::Evidence(cmd) => cmd.run(),
        Command::Hmi(cmd) => cmd.run(),
        Command::NamesFrom(cmd) => cmd.run(),
        Command::TakeNames(cmd) => cmd.run(),
        Command::CodeNames(cmd) => cmd.run(),
        Command::Names(cmd) => cmd.run(),
        Command::Accept(cmd) => cmd.run(),
        Command::Reject(cmd) => cmd.run(),
        Command::Withdraw(cmd) => cmd.run(),
        Command::Recheck(cmd) => cmd.run(),
        Command::Project(cmd) => cmd.run(),
        Command::Inspect(cmd) => cmd.run(),
        Command::Compare(cmd) => cmd.run(),
        Command::Merge(cmd) => cmd.run(),
        Command::Online(cmd) => cmd.run(),
        Command::Verify(cmd) => cmd.run(),
        Command::TiaVerify(cmd) => cmd.run(),
        Command::AcceptDiff(cmd) => cmd.run(),
        Command::KeepOriginal(cmd) => cmd.run(),
        Command::Chain(cmd) => cmd.run(),
        Command::Runs(cmd) => cmd.run(),
        Command::Vm(cmd) => cmd.run(),
        Command::Sysif(cmd) => cmd.run(),
        Command::Card(cmd) => cmd.run(),
    }
}
