use clap::Subcommand;
use sclbench_cli::{exit::Failure, sysif};
use std::path::PathBuf;

#[derive(clap::Args)]
/// The Standard Library interface table: make it from STEP 7's Standard Library or say which one is in use
pub struct Sysif {
    #[command(subcommand)]
    action: SysifCommand,
}

#[derive(Subcommand)]
enum SysifCommand {
    /// Build the SFC/SFB interface table from a STEP 7 Standard Library folder (or .s7l) and keep it in the user's cache; --out writes only the table file
    Build {
        /// STEP 7's Standard Library folder (a copied folder or its .s7l file)
        library: PathBuf,
        /// Write the table to this file instead of the user's cache
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Say which Standard Library interface table this run uses
    Status,
}

impl Sysif {
    pub fn run(self) -> Result<(), Failure> {
        match self.action {
            SysifCommand::Build { library, out } => sysif::build_command(&library, out.as_deref()),
            SysifCommand::Status => sysif::status(),
        }
    }
}
