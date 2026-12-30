use clap::Subcommand;
use sclbench_cli::{docs, exit::Failure, project};
use std::path::PathBuf;

#[derive(clap::Args)]
/// The plant's texts: manuals and descriptions kept in the project
///
/// The plant's texts: `add` keeps manuals and descriptions in the project as originals (UTF-8, UTF-16 or cp1251/cp1252, read like an IO list; a PDF or a Word/Excel/ODF file is refused with the way to get text), and the command without `add` lists them. Added texts are exported into `DIR/docs/` by `sclbench export` so an agent can cite them when naming variables.
pub struct Docs {
    /// The .sclb
    project: PathBuf,
    /// Print JSON instead of text
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    action: Option<DocsAction>,
}

impl Docs {
    pub fn run(self) -> Result<(), Failure> {
        let Self {
            project,
            json,
            action,
        } = self;
        match action {
            None => docs::list(&project, json),
            // the documents go into the export folder an agent greps
            Some(DocsAction::Add { file, replace }) => project::export::follow(
                &project,
                docs::add(&docs::Add {
                    project: &project,
                    files: &file,
                    replace,
                    json,
                }),
            ),
        }
    }
}

#[derive(Subcommand)]
enum DocsAction {
    /// Keep text files of the plant (descriptions, manuals, function descriptions, alarm lists) in the project as originals of their own: each file whole, under its own name, in the encoding it came in. A file of a name kept already is refused unless --replace
    Add {
        /// The text files: .txt, .md, .csv, .sdf, ... (a PDF or a Word/Excel/ODF file is refused with the way to get text)
        #[arg(required = true)]
        file: Vec<PathBuf>,
        /// Keep a file in place of the document of the same name
        #[arg(long)]
        replace: bool,
    },
}
