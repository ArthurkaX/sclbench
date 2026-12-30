use clap::Subcommand;
use sclbench_cli::{exit::Failure, io, project};
use std::path::PathBuf;

#[derive(clap::Args)]
/// The user's IO list as evidence for the names of the I/Q/PI/PQ symbols
///
/// The user's IO list (addresses, tags, descriptions) as evidence for the names of the I/Q/PI/PQ symbols: `import` keeps a list and proposes its rows, `check` compares it with the IO the code uses, `template` writes the table to fill. Typical order: `io template PLANT.sclb IO.xlsx` -> fill in Tag and Description -> `io import PLANT.sclb IO.xlsx` -> `io check PLANT.sclb`.
pub struct Io {
    #[command(subcommand)]
    action: IoCommand,
}

impl Io {
    pub fn run(self) -> Result<(), Failure> {
        let Self { action } = self;
        match action {
            IoCommand::Import {
                project,
                file,
                folder,
                dry_run,
                json,
            } => {
                let done = io::import(
                    &project,
                    &io::Request {
                        file: &file,
                        folder: folder.as_deref(),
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
                missing,
            } => io::write(
                &project,
                &out,
                &io::Ask {
                    folder: folder.as_deref(),
                    force,
                    missing,
                },
            ),
        }
    }
}

#[derive(Subcommand)]
enum IoCommand {
    /// Read an IO list (the strict .xlsx/CSV template or a STEP 7 symbol table export) and propose its rows for the symbols at their addresses
    ///
    /// Read an IO list and propose its rows for the symbols at their addresses: the tag is the name (when it passes rename's checks), the description the comment (80 characters at most), the source `io-truth` and the why `IO list FILE:ROW: TAG | DESCRIPTION`, quoting Device and Sheet when given. The strict header is exact: `Address ; Tag ; Type ; Description ; Device ; Sheet`, then optionally the reference columns `Symbol now ; Comment now ; Used in` from the right; in CSV `;`, `,` and TAB are told by the exact header, in .xlsx the only sheet or the sheet named IO is read (a date, formula, error or non-whole number cell in a fill column is a row error saying to enter it as text; shared, inline and rich text are read); every error is listed before anything is written (unreadable or impossible address, an address twice, a Type of another width or unknown, text in Device or Sheet without Tag or Description, more cells than columns, a CSV Tag/Device Excel made into `#NAME?`, `0` or `#REF!` with the advice to use .xlsx); `--json` gives a refusal as a list of `{row, column, reason}`. Type is filled by the template from the width (BOOL, BYTE, WORD, DWORD) and may be another type of the same width (INT, REAL ...); a row with neither Tag nor Description is counted blank, an address the program does not use is kept as spare. A tag that cannot be a name is listed name-needed, a conflict is not proposed, a second row for an address is an error. The list is kept in the project as an original, for `io check` and `status`. STEP 7 symbol tables (.sdf or fixed-width Symbols.asc) are read as before; .xls, .xlsm, .xlsb, .ods and encrypted workbooks are refused with what to do. Addresses match across the peripheral area and widths by rule (PIW n <-> IW n, PQW n <-> QW n; dword/word/byte/bit splits); a width split keeps the row's own address and lists the program addresses it covers or is covered by in `matched`/`rule`
    Import {
        /// The .sclb
        project: PathBuf,
        /// The list: .xlsx, .csv, .tsv, .txt, .sdf or .asc (fixed-width Symbols.asc)
        file: PathBuf,
        /// Block folder id; defaults to the only live folder with blocks, needed when several live folders have blocks
        #[arg(long)]
        folder: Option<String>,
        /// Report what would be proposed and change nothing
        #[arg(long)]
        dry_run: bool,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// Compare the imported IO lists with the IO the code uses; addresses match across the peripheral area (PIW 256 <-> IW 256, PQW <-> QW) and width splits (ID 120 <-> IW 120 + IW 122, bytes/bits), and the output names the rule that matched
    Check {
        /// The .sclb
        project: PathBuf,
        /// Block folder id; defaults to the only live folder with blocks, needed when several live folders have blocks
        #[arg(long)]
        folder: Option<String>,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// Write the strict IO table the user fills at intake (.xlsx or CSV by extension)
    Template {
        /// The .sclb
        project: PathBuf,
        /// The .xlsx or CSV to write (by extension)
        out: PathBuf,
        /// Block folder id; defaults to the only live folder with blocks, needed when several live folders have blocks
        #[arg(long)]
        folder: Option<String>,
        /// Write over OUT when it exists
        #[arg(long)]
        force: bool,
        /// Write only the addresses no kept IO list describes yet
        #[arg(long)]
        missing: bool,
    },
}
