//! `sclbench-gui [PROJECT [BLOCK]]` (a project folder or a `.sclb`; without
//! one, a welcome screen that opens or creates one, with its guide): a window on what sclbench makes of a
//! STEP 7 project. The tree on the left follows SIMATIC Manager (project,
//! station, CPU, S7 program with its sources, blocks by type and symbols) and marks each block with what the lifter made of
//! it; the right side shows the lifted SCL or the STL of the selected block,
//! its declarations above its code as the SIMATIC editors show them.
//!
//! The project is read only; on a `.sclb` the variables of FCs and FBs are
//! named (F2 or a double click on a declaration) and the agents' proposals
//! decided (the Names button, whole filtered lists at once), through the name
//! layer. Without a BLOCK the window opens on the summary of the project. The data comes from
//! `sclbench_cli::project::view`, the same code the command line prints from.

// a release build is a window alone: no console appears beside it (a debug build keeps one, for
// the messages a run prints)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ab;
mod chain;
mod compare;
mod decl_table;
mod guide;
mod names;
mod naming_run;
mod pipeline;
mod proposals;
mod settings;
mod summary;
mod sys;
mod tree;
mod workbench;

use gpui_kit::*;
use sclbench_cli::project::view::ProjectView;
use std::{path::PathBuf, sync::Arc};
use sys::{platform, process};
use workbench::BlockKey;
use workbench::shell::Shell;

fn main() {
    let mut args = std::env::args_os().skip(1);
    let Some(path) = args.next().map(PathBuf::from) else {
        // no project: the welcome screen, which opens one
        return run(None);
    };
    // the settings remembered per store are keyed by its path: one spelling
    // for `plant.sclb`, `./plant.sclb` and the full path
    let path = sclbench_cli::project::platform::canonicalize(&path).unwrap_or(path);
    let project = match ProjectView::open(&path) {
        Ok(project) => Arc::new(project),
        Err(error) => {
            eprintln!("{}: {error}", path.display());
            std::process::exit(1);
        }
    };
    let first = args
        .next()
        .and_then(|name| find(&project, &name.to_string_lossy()));
    run(Some((project, first)));
}

/// The window, on `opened` (with the block to show) or on the welcome screen.
fn run(opened: Option<(Arc<ProjectView>, Option<BlockKey>)>) {
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        tree::panel::bind_keys(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(size(px(1280.), px(800.)), cx)),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            let settings = settings::Settings::load();
            settings::apply_theme(settings.theme, window, cx);
            cx.new(|cx| match opened {
                Some((project, first)) => Shell::with_project(project, first, window, cx),
                None => Shell::welcome(window, cx),
            })
        })
        .expect("the platform opens a window");
    });
}

/// Block `name` (`FB10`, `fb10`) in the first program that has it.
fn find(project: &ProjectView, name: &str) -> Option<BlockKey> {
    project
        .programs
        .iter()
        .enumerate()
        .find_map(|(program, p)| {
            let entry = p.entry_index(name)?;
            Some(BlockKey { program, entry })
        })
}
