//! WinCC flexible panel evidence from files, backups and project stores:
//! `hmi show` reads one `PDATA.FWX` file, a panel kept in a `.sclb`, or the
//! tags, alarms, texts, text lists and languages of a WinCC flexible `.hmi`
//! project database (read only; screen layout, field tags and constant limits included);
//! `hmi add`, `hmi list` and `hmi extract` keep, list and extract panel
//! originals; [`join`] matches their evidence to the program's DB layouts,
//! and [`propose`] turns meaningful tag names into proposals.

pub mod context;
pub mod diff;
pub mod dump;
pub mod export;
mod extract;
pub mod join;
mod output;
mod project_db;
mod project_events;
pub mod propose;
mod show;
mod store;

pub use dump::run as dump;
pub use extract::run as extract;
pub use show::run;
pub use store::{add, list};

/// Whether `path` names a `.sclb` store (the same test the rest of the
/// command line uses).
pub(crate) fn is_store(path: &std::path::Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("sclb"))
}

/// `.hmi` project databases kept in the store, by name (metadata only).
pub(crate) fn kept_project_names(
    path: &std::path::Path,
) -> Result<Vec<String>, crate::exit::Failure> {
    if !is_store(path) {
        return Ok(Vec::new());
    }
    let store =
        sclbench_db::Store::open(path).map_err(|e| crate::exit::Failure::input(e.to_string()))?;
    Ok(store
        .hmi_originals()
        .map_err(|e| crate::exit::Failure::input(e.to_string()))?
        .into_iter()
        .filter(|o| o.kind == sclbench_db::OriginalKind::HmiProject)
        .map(|o| o.name)
        .collect())
}

/// How a command that does not use kept `.hmi` project databases yet names
/// them: as kept, and not used here.
pub(crate) fn kept_project_note(name: &str, command: &str) -> String {
    format!(
        "{name} is kept as a WinCC flexible .hmi project database; hmi {command} does not use it yet"
    )
}
