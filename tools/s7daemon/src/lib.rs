//! s7daemon: a tray companion for SIMATIC Manager (STEP 7 V5.x) that keeps a git
//! folder of STL sources in step with the open project, as cds-text-sync does for CODESYS. See
//! README.md.

pub mod blocks;
pub mod cli;
pub mod config;
pub mod desktop;
pub mod git;
pub mod ops;
pub mod progress;
pub mod s7p_read;
pub mod sources;
pub mod step7;
pub mod symbols;
pub mod sync;
pub mod util;
