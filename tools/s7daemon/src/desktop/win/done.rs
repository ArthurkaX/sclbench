use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Done {
    pub(super) what: String,
    /// The project the run was of (`ProjectRef::key`), for the quick window's failure line.
    pub(super) project: Option<String>,
    /// What a click on the balloon opens.
    pub(super) open: Option<String>,
    pub(super) result: Result<String, String>,
    /// No balloon: a read or dry run the window asked for (a DB's startup values, a keep check).
    pub(super) quiet: bool,
    /// The channel's `done` event of a tray run (`write_build` sends its own from its thread).
    pub(super) event: Option<Finished>,
    /// The online-diff window's state, for a run of row 6.
    pub(super) online: Option<OnlineDone>,
    /// One block's difference for the online-diff window.
    pub(super) online_diff: Option<OnlineDiffDone>,
    /// One block's "Take from CPU" result for the online-diff window.
    pub(super) online_restore: Option<OnlineRestoreDone>,
    /// Row 3 Compare's finished state for the shared comparison window.
    pub(super) compare: Option<CompareDone>,
    /// TIA export cleanup carried back to the tray thread (never mutate `STATE` on a worker).
    pub(super) tia: Option<TiaDone>,
}

/// Data carried back from a finished TIA export or create worker thread.
pub(super) struct TiaDone {
    pub(super) pid: u32,
    pub(super) sync_dir: Option<PathBuf>,
    pub(super) note: Option<String>,
}

/// What a finished comparison hands to the online-diff window.
pub(super) struct OnlineDone {
    pub(super) project: String,
    pub(super) manager: Option<isize>,
    pub(super) state: OnlineState,
    /// The program STEP 7 compared (from the listing), when the selection named none: F5, a
    /// block's difference and a take then use the same block folder.
    pub(super) program: Option<ProgramRef>,
    /// The comparison source: the CPU, the upload project or STEP 7 against disk.
    pub(super) origin: crate::desktop::online_diff::Origin,
}

/// What a finished block difference hands to the online-diff window.
pub(super) struct OnlineDiffDone {
    pub(super) project: String,
    pub(super) block: String,
    pub(super) state: DiffState,
    /// The scratch copy the block was uploaded into (kept for taking it from the CPU).
    pub(super) scratch: PathBuf,
}

/// What a finished "Take from CPU" hands to the online-diff window.
pub(super) struct OnlineRestoreDone {
    pub(super) project: String,
    pub(super) block: String,
    pub(super) state: RestoreState,
    /// The scratch copy a startup-values read uploaded the block into: the write then reuses it
    /// instead of uploading again.
    pub(super) scratch: Option<PathBuf>,
}

/// What row 3 Compare hands the comparison window: the two view folders and one block's texts
/// are read from them when the window asks.
pub(super) struct CompareDone {
    pub(super) project: String,
    pub(super) info_project: ProjectRef,
    pub(super) manager: Option<isize>,
    pub(super) sync: Option<String>,
    pub(super) disk_dir: PathBuf,
    pub(super) step7_dir: PathBuf,
    pub(super) state: OnlineState,
    pub(super) notes: BTreeMap<String, String>,
    pub(super) errors: BTreeSet<String>,
}

/// What F5 repeats in the comparison window for row 3.
#[derive(Clone)]
pub(super) struct CompareTarget {
    pub(super) project: ProjectRef,
    pub(super) sync: Option<String>,
    pub(super) disk_dir: PathBuf,
    pub(super) step7_dir: PathBuf,
    pub(super) notes: BTreeMap<String, String>,
    pub(super) errors: BTreeSet<String>,
}

/// What the next F5 repeats.
#[derive(Debug, Clone)]
pub(super) struct OnlineTarget {
    pub(super) project: ProjectRef,
    pub(super) program: Option<ProgramRef>,
    pub(super) manager: Option<isize>,
    pub(super) sync: Option<String>,
}

/// What row `U` compares and takes from: the prepared upload project on disk, read only.
#[derive(Debug, Clone)]
pub(super) struct UploadTarget {
    pub(super) project: ProjectRef,
    /// The project's program (the destination of a take).
    pub(super) program: ProgramRef,
    /// The upload's program and its Blocks folder id.
    pub(super) upload_program: ProgramRef,
    pub(super) upload_folder: Option<String>,
    pub(super) upload: PathBuf,
    pub(super) manager: Option<isize>,
    pub(super) sync: Option<String>,
}
