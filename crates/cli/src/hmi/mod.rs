//! WinCC flexible panel evidence from files, backups and project stores:
//! `hmi show` reads one `PDATA.FWX` file or a panel kept in a `.sclb`;
//! `hmi add`, `hmi list` and `hmi extract` keep, list and extract panel
//! originals; [`join`] matches their evidence to the program's DB layouts,
//! and [`propose`] turns meaningful tag names into proposals.

pub mod context;
pub mod dump;
pub mod export;
mod extract;
pub mod join;
mod output;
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
