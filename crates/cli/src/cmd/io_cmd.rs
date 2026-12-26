use clap::Subcommand;
use sclbench_cli::{exit::Failure, io, project};
use std::path::PathBuf;

#[derive(clap::Args)]
/// The user's IO list as evidence for the names of the I/Q/PI/PQ symbols
///
/// The user's IO list (addresses, tags, descriptions) as evidence for the names of the I/Q/PI/PQ symbols: `import` keeps a list and proposes its rows, `check` compares it with the IO the code uses, `template` writes the table to fill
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
                sheet_cols,
                dry_run,
                json,
            } => {
                let done = io::import(
                    &project,
                    &io::Request {
                        file: &file,
                        folder: folder.as_deref(),
                        columns: sheet_cols.as_deref(),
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
            } => io::write(
                &project,
                &out,
                &io::Ask {
                    folder: folder.as_deref(),
                    force,
                },
            ),
        }
    }
}

#[derive(Subcommand)]
enum IoCommand {
    /// Read an IO list (CSV, TSV or a STEP 7 symbol table export) and propose its rows for the symbols at their addresses
    ///
    /// Read an IO list (CSV or TSV with ; , or TAB, UTF-8, UTF-16 or cp1251/cp1252; or a STEP 7 symbol table export, .sdf or fixed-width Symbols.asc) and propose its rows for the symbols at their addresses: the tag is the name (when it passes rename's checks), the description the comment (80 characters at most), the source `io-truth` and the why `IO list FILE:ROW: TAG | DESCRIPTION`. The addresses may be written `I 0.0`, `I0.0`, `E 0.0`, `%I0.0`, `IW 256`, `PEW256`, `A 4.1` ...; a row that reads as none is listed as skipped. A row whose address is named already (another name than the tag) is a conflict and not proposed; a tag that cannot be a name is listed as name-needed with the tag and description for an agent to name; a second row for an address is a duplicate and left out. The list is kept in the project as an original, for `io check` and `status`. An .xlsx is not read: convert it first (soffice --headless --convert-to csv FILE.xlsx). The columns are found by their header (address/Adresse/operand, name/tag/symbol, comment/Kommentar, and optionally type/Datentyp, each also by its Russian word), or given with --sheet-cols; without either (no header row, or one in another language) they are told from the cells: the column reading as addresses, one word a row for the name, several words for the description, data types for the type; the summary says so with the --sheet-cols line that reads the list the same way, and when the cells do not tell them apart the error gives the line to try. A type column gives the symbol its data type when it names an elementary type other than the address's width (INT on PQW 256); a type the width cannot hold is left out with a note. Addresses match across the peripheral area and widths by rule (PIW n <-> IW n, PQW n <-> QW n, PIB/PID/PQB/PQD likewise; a dword against its two words or four bytes, a word against its bytes/bits) and the report says which rule matched. A same-shape match (exact or peripheral) proposes under the program's address; a width split keeps the row's own address and lists in the detail (and JSON `matched`/`rule`) every program address it covers or is covered by, without moving the tag across widths
    Import {
        /// The .sclb
        project: PathBuf,
        /// The list: .csv, .tsv, .txt, .sdf or .asc (fixed-width Symbols.asc)
        file: PathBuf,
        /// Block folder id; defaults to the only live folder with blocks, needed when several live folders have blocks
        #[arg(long)]
        folder: Option<String>,
        /// Columns counted from 1 when the list has no header row: address=1,name=2,comment=3,type=4 (name or comment may be left out, type too)
        #[arg(long, value_name = "SPEC")]
        sheet_cols: Option<String>,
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
    /// Write the IO table the user fills at intake
    Template {
        /// The .sclb
        project: PathBuf,
        /// The CSV to write
        out: PathBuf,
        /// Block folder id; defaults to the only live folder with blocks, needed when several live folders have blocks
        #[arg(long)]
        folder: Option<String>,
        /// Write over OUT when it exists
        #[arg(long)]
        force: bool,
    },
}
