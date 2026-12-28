//! `keep-original`: put the stored original of one block into the written copy, cut the block's
//! unit out of its STEP 7 sources, and record the keep. The target is the copy the `.sclb`'s
//! last write recorded, never the user's original project.

mod cli;
mod outcome;
mod plan;
mod rollback;
mod run;
mod source;
mod sync;

pub use cli::{CliKeepHost, USAGE, cli_main_with};
pub use outcome::{KeepOutcome, KeepRequest, KeepSource, require_fingerprint};
#[allow(unused_imports)]
pub(crate) use run::run_keep_locked;
pub use run::{run_keep, run_keep_with_lock};
