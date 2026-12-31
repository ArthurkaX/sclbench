//! s7daemon.exe, the tray companion of SIMATIC Manager (tools/s7daemon/README.md). The tray, the
//! hotkey and STEP 7 are the s7daemon library's, on a thread of their own; the quick window is
//! drawn by gpui on the main thread. The Win32 menu takes its place when gpui cannot start or
//! `menu = classic` is set. With arguments, the command line (`--detect`, `export|import|compare|
//! status|commit …`; `s7daemon-cli` is the same as a console program). Elsewhere than on Windows
//! it opens the window on a made-up project, to look at it.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod choices;
mod conflicts;
mod nav;
mod online_diff;
#[cfg(windows)]
mod online_win;
#[cfg(any(windows, test))]
mod picker;
mod popup;
#[cfg(windows)]
mod review_win;
mod start;
mod theme;
#[cfg(windows)]
mod win;

#[cfg(windows)]
use win::{
    focus_back, key_age_ms, pick_documents, pick_io, pick_offline, pick_owner, pick_panels,
    pick_tia_order, pick_upload, resize,
};

#[cfg(not(windows))]
fn pick_owner(_window: &gpui_kit::Window) -> usize {
    0
}

#[cfg(not(windows))]
fn pick_panels(
    owner: usize,
    initial: Option<&std::path::Path>,
) -> Result<Vec<std::path::PathBuf>, String> {
    demo::pick_panels(owner, initial)
}

#[cfg(not(windows))]
fn pick_io(
    owner: usize,
    initial: Option<&std::path::Path>,
) -> Result<Vec<std::path::PathBuf>, String> {
    demo::pick_io(owner, initial)
}

#[cfg(not(windows))]
fn pick_documents(
    owner: usize,
    initial: Option<&std::path::Path>,
) -> Result<Vec<std::path::PathBuf>, String> {
    demo::pick_documents(owner, initial)
}

#[cfg(not(windows))]
fn pick_offline(owner: usize) -> Result<Vec<std::path::PathBuf>, String> {
    demo::pick_offline(owner)
}

#[cfg(not(windows))]
fn pick_upload(
    owner: usize,
    initial: Option<&std::path::Path>,
) -> Result<Vec<std::path::PathBuf>, String> {
    demo::pick_upload(owner, initial)
}

#[cfg(not(windows))]
fn pick_tia_order(
    owner: usize,
    initial: Option<&std::path::Path>,
) -> Result<Vec<std::path::PathBuf>, String> {
    demo::pick_tia_order(owner, initial)
}

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    s7daemon::desktop::win::attach_console();
    if args.first().is_some_and(|a| a == "--detect") {
        s7daemon::desktop::win::detect_report();
        return;
    }
    if !args.is_empty() {
        std::process::exit(s7daemon::desktop::win::cli(&args));
    }
    if s7daemon::desktop::win::first_instance() {
        win::run();
    }
}

#[cfg(not(windows))]
mod demo;

#[cfg(not(windows))]
fn key_age_ms() -> Option<u32> {
    None
}

#[cfg(not(windows))]
fn focus_back(_window: &mut gpui_kit::Window, _cx: &mut gpui_kit::App) {}

#[cfg(not(windows))]
fn resize(window: &mut gpui_kit::Window, height: f32, _: &mut gpui_kit::App) {
    window.resize(gpui_kit::size(
        gpui_kit::px(popup::WIDTH),
        gpui_kit::px(height),
    ));
}

#[cfg(not(windows))]
fn main() {
    if let Err(e) = start::window(demo::run) {
        eprintln!("s7daemon: {e}");
        std::process::exit(1);
    }
}
