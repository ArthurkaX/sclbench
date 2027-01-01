//! `sclbench io`: the user's IO list as evidence for the names of the I/Q
//! symbols. `import` keeps the list as the original it is and proposes each
//! row's tag and description for the symbol at its address (source
//! `io-truth`, told apart from an agent's guess); `check` says which IO
//! the code uses that the list does not hold, and which entries of the list
//! the code never uses (a spare channel or a wrong address); `template`
//! writes the strict table the user fills at intake.

mod address;
pub mod card;
pub mod card_build;
pub mod card_tags;
pub mod card_text;
mod check;
pub(crate) mod given;
mod import;
mod read;
mod table;
mod template;
mod xlsx;

pub use check::{Summary, check, summary};
pub use import::{Request, import};
pub use template::{Ask, write};

use crate::exit::Failure;

/// What is said of a kept list from an earlier version whose format is
/// not the strict template.
pub(crate) const EARLIER_NOTE: &str = "earlier format, not read; import it again from the template";

/// An IO list parsed again from its stored bytes: what a list gives is
/// derived by the rules of the version at hand, as the lifted SCL is.
pub(crate) struct Stored {
    pub file: String,
    pub parsed: table::Parsed,
}

/// The stored lists: those the strict template reads, and the names of
/// those from earlier versions that are listed and not read.
pub(crate) struct StoredLists {
    pub read: Vec<Stored>,
    pub earlier: Vec<String>,
}

/// Every stored list, parsed by the strict template (or its own format for
/// a STEP 7 symbol table). A kept list whose format is not the template is
/// listed as earlier, never an error.
pub(crate) fn stored(store: &sclbench_db::Store) -> Result<StoredLists, Failure> {
    let mut lists = StoredLists {
        read: Vec::new(),
        earlier: Vec::new(),
    };
    for list in store
        .io_lists()
        .map_err(|e| Failure::input(e.to_string()))?
    {
        let file = file_name(&list.imported_from);
        match read::read(&file, &list.bytes) {
            Ok(parsed) => lists.read.push(Stored { file, parsed }),
            Err(_) => lists.earlier.push(file),
        }
    }
    Ok(lists)
}

/// The last part of a path.
fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned()
}
