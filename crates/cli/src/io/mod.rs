//! `sclbench io`: the user's IO list as evidence for the names of the I/Q
//! symbols. `import` keeps the list as the original it is and proposes each
//! row's tag and description for the symbol at its address (source
//! `io-truth`, told apart from an agent's guess); `check` says which IO
//! the code uses that the list does not hold, and which entries of the list
//! the code never uses (a spare channel or a wrong address); `template`
//! writes the table the user fills at intake.

mod address;
mod check;
mod import;
mod table;
mod template;

pub use check::{Summary, check, summary};
pub use import::{Request, import};
pub use template::{Ask, write};

use crate::exit::Failure;

/// An IO list parsed again from its stored bytes: what a list gives is
/// derived by the rules of the version at hand, as the lifted SCL is.
pub(crate) struct Stored {
    pub file: String,
    pub parsed: table::Parsed,
}

/// Every stored list, parsed with the options it was imported with.
pub(crate) fn stored(store: &sclbench_db::Store) -> Result<Vec<Stored>, Failure> {
    let mut all = Vec::new();
    for list in store
        .io_lists()
        .map_err(|e| Failure::input(e.to_string()))?
    {
        let file = file_name(&list.imported_from);
        let columns = match list.options.is_empty() {
            true => None,
            false => Some(table::Columns::parse(&list.options).map_err(Failure::input)?),
        };
        let parsed = table::parse(&file, &list.bytes, columns)
            .map_err(|why| Failure::input(format!("{file}: {why}")))?;
        all.push(Stored { file, parsed });
    }
    Ok(all)
}

/// The last part of a path.
fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned()
}
